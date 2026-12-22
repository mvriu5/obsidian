// Real Practice duels under load. Without --run this file never starts a server.
import {createHash} from 'node:crypto'
import {createReadStream} from 'node:fs'
import {appendFile,realpath,rm,writeFile} from 'node:fs/promises'
import {resolve} from 'node:path'
import {monitorEventLoopDelay} from 'node:perf_hooks'
import {setTimeout as delay} from 'node:timers/promises'
import {fileURLToPath} from 'node:url'
import {parseArgs} from 'node:util'
import assert from 'node:assert/strict'
import {vi,floats} from './lab/client.mjs'
import {Lab} from './lab/lab.mjs'
import {randomFrom} from './lab/fight.mjs'
import {kits,lineup,resolvePing,skills} from './lab/rules.mjs'
import {Sandbox,labDashboardUrl} from './lab/sandbox.mjs'
import {inventory,lobbyReady,verifyGroup,verifyScore} from './lab/scenarios.mjs'

const usage='node tools/combat-benchmark.mjs --run <exe> [--clients 25|50] [--minutes 3] [--kit <kit>] [--ping -1|0|10..150] [--jitter 0..100] [--loss 0..20] [--skill mixed|beginner|average|expert] [--seed 1] [--keep] | --self-test | --check <report.jsonl>'
// Hotbar slot holding placeable blocks. A leftover block at the probe cell
// rejects the next placement, so a successful one proves the arena was reset.
export const blockSlots={builduhc:3,bridge:3,bedfight:1,fireballfight:1}
const seconds=kit=>['gapple','boxing','soup','bridge','bedfight','fireballfight'].includes(kit)?75:40
const bounded=(raw,min,max)=>{
  const n=Number(raw)
  assert(Number.isInteger(n)&&n>=min&&n<=max,'Expected '+min+'..'+max)
  return n
}
const mean=rows=>rows.reduce((a,b)=>a+b,0)/rows.length
const round=n=>Math.round(n*100)/100

export function summarize(rows){
  const [config,...rest]=rows,end=rest.pop()
  assert(end?.done===true,end?.error||'Incomplete run')
  // Joining and the first countdown carry no combat load.
  const samples=rest.filter(r=>r.fighting>=config.pairs)
  assert(samples.length>=3,'Too few samples with active fights')
  const values=pick=>samples.map(pick)
  const stages={}
  for(const s of samples)for(const {name,ms} of s.stages)(stages[name]??=[]).push(ms)
  const last=rest.at(-1),span=last.seconds-rest[0].seconds
  return {clients:config.clients,pairs:config.pairs,samples:samples.length,meanFighting:round(mean(values(s=>s.fighting))),
    minTps:Math.min(...values(s=>s.tps)),meanTps:round(mean(values(s=>s.tps))),meanMspt:round(mean(values(s=>s.mspt))),
    worstTickP95Ms:Math.max(...values(s=>s.tick.p95)),peakTickMs:Math.max(...values(s=>s.tick.peak)),
    cpuMeanPct:round(mean(values(s=>s.cpu))),cpuPeakPct:Math.max(...values(s=>s.cpu)),
    ramMeanMiB:round(mean(values(s=>s.ram))),ramPeakMiB:Math.max(...values(s=>s.ram)),
    inKiBps:round(mean(values(s=>s.network.inKiB))),outKiBps:round(mean(values(s=>s.network.outKiB))),
    attacksPerSecond:round((last.attacks-rest[0].attacks)/span),driverHz:round((last.ticks-rest[0].ticks)/span),
    driverLoopP99Ms:last.driverLoopP99Ms,matches:end.matches,forfeits:end.forfeits,resets:end.resets,kits:end.kits,
    flags:end.flags,telemetryErrors:end.telemetryErrors,
    corrections:Object.fromEntries(Object.entries(end.corrections||{}).map(([k,v])=>[k,v.count])),stages:Object.fromEntries(Object.entries(stages).map(([k,v])=>[k,round(mean(v))]))}
}
// Limits for CI. Shared runners are noisy, so these only catch clear regressions.
export function regressions(r){
  const out=[]
  if(r.driverHz<18)out.push('driver too slow: '+r.driverHz+' Hz')
  if(r.telemetryErrors)out.push('lost dashboard reads: '+r.telemetryErrors)
  if(r.meanTps<19.5)out.push('mean TPS '+r.meanTps)
  if(r.meanMspt>25)out.push('mean MSPT '+r.meanMspt)
  if(r.attacksPerSecond<r.pairs)out.push('too little combat: '+r.attacksPerSecond+' attacks/s')
  return out
}

function selfTest(){
  const row=(i,extra={})=>({seconds:i*5,fighting:24,tps:20,mspt:2+i,cpu:3,ram:90,tick:{p95:4,peak:9},network:{inKiB:30,outKiB:200},
    stages:[{name:'Simulation',ms:1}],attacks:i*300,ticks:i*100,driverLoopP99Ms:20,...extra})
  const rows=[{clients:25,pairs:12},row(0,{fighting:0,tps:1}),row(1),row(2),row(3),
    {done:true,matches:20,forfeits:2,resets:4,kits:{sumo:2},flags:{}}]
  const r=summarize(rows)
  assert.equal(r.minTps,20)
  assert.equal(r.meanMspt,4)
  assert.equal(r.attacksPerSecond,60)
  assert.equal(r.driverHz,20)
  assert.deepEqual(regressions(r),[])
  assert.equal(regressions({...r,meanTps:18,attacksPerSecond:3}).length,2)
  assert.throws(()=>summarize([...rows.slice(0,-1),{done:false,error:'x'}]))
  const [a,b]=[randomFrom(4),randomFrom(4)]
  assert.deepEqual([a(),a()],[b(),b()])
  assert(Object.keys(blockSlots).every(k=>kits.includes(k)))
  console.log('Offline combat benchmark checks passed')
}

async function hash(file){
  const h=createHash('sha256')
  for await(const bytes of createReadStream(file))h.update(bytes)
  return h.digest('hex')
}

async function run(exe,o){
  const output=resolve('benchmark-combat-'+Date.now()+'.jsonl')
  const pairs=Math.floor(o.clients/2)
  await writeFile(output,JSON.stringify({...o,pairs,scenario:'duels-v1',binary:await hash(exe),started:new Date().toISOString()})+'\n',{flag:'wx'})
  console.log(output)
  const record=row=>appendFile(output,JSON.stringify(row)+'\n')
  const stop=new AbortController(),{signal}=stop
  const interrupt=()=>stop.abort(Error('Interrupted'))
  process.on('SIGINT',interrupt)
  process.on('SIGTERM',interrupt)
  const sandbox=new Sandbox(exe),lab=new Lab(sandbox)
  lab.random=randomFrom(o.seed)
  const loop=monitorEventLoopDelay({resolution:10})
  let ticks=0,ticking=true,timer,matches=0,forfeits=0,resets=0,attacks=0,deadline=Infinity,error
  const played={}
  const sleep=ms=>delay(ms,undefined,{signal})
  async function wait(ok,why,ms=15000){
    const end=Date.now()+ms
    while(!ok()){
      signal.throwIfAborted()
      assert(Date.now()<end,'Timeout: '+why())
      await sleep(50)
    }
  }
  // Deadline based, because setInterval drifts below 20 Hz on Windows.
  function drive(next){
    if(!ticking)return
    lab.tick()
    ticks++
    const now=performance.now()
    next=Math.max(next+50,now-50)
    timer=setTimeout(drive,Math.max(0,next-now),next)
  }
  async function probe(group,kit){
    const slot=blockSlots[kit]
    if(slot===undefined)return
    const p=group.find(q=>q.client.pos[0]>0),c=p.client,before=c.slots[36+slot].count
    const pos=Buffer.alloc(8)
    pos.writeBigUInt64BE((10n<<38n)|(2n<<12n)|64n)
    c.send(54,Buffer.from([0,slot]))
    c.send(66,vi(0),pos,vi(1),floats(.5,1,.5),Buffer.alloc(2),vi(1))
    await wait(()=>c.slots[36+slot].count===before-1,()=>p.name+' '+kit+' arena not reset')
    p.fighter.reset()
    resets++
  }
  async function duel(group,kit){
    const [a,b]=group,label=()=>kit+' '+a.name+'('+a.status+') vs '+b.name+'('+b.status+')'
    for(const p of group)Object.assign(p,{mode:'passive',result:'',delta:null,enemies:null})
    a.client.command('duel '+b.name+' '+kit)
    await wait(()=>b.messages.some(s=>s.startsWith(a.name+' fordert dich heraus')),()=>'invite '+label())
    b.messages.length=0
    b.client.command('accept '+a.name)
    await wait(()=>group.every(p=>p.status==='Kampf'),()=>'countdown '+label())
    verifyGroup(group,kit)
    await probe(group,kit)
    for(const p of group){p.enemies=[group.find(q=>q!==p).name];p.mode='fight'}
    const end=Math.min(Date.now()+seconds(kit)*1000,deadline+5000)
    while(!group.some(p=>p.result)&&Date.now()<end)await sleep(100)
    if(!group.some(p=>p.result)){
      forfeits++
      a.client.command('leave')
    }
    await wait(()=>group.every(p=>p.result&&p.status==='Lobby'),()=>'result '+label(),20000)
    await wait(()=>group.every(p=>inventory(p)===p.original&&p.client.hp===20),()=>'inventory '+label())
    if(group.every(p=>p.result!=='draw'))verifyScore(group,false)
    matches++
    played[kit]=(played[kit]||0)+1
  }
  async function series(group,index){
    for(let i=0;Date.now()<deadline;i++)await duel(group,o.kit||kits[(index+i)%kits.length])
  }
  async function state(){
    const res=await fetch(labDashboardUrl+'/api/state',{signal:AbortSignal.timeout(4000)})
    assert(res.ok,'Dashboard HTTP '+res.status)
    return res.json()
  }
  let flags={},telemetryErrors=0
  const corrections={}
  try{
    await sandbox.start(text=>lab.log(text),reason=>stop.abort(Error(reason)),true)
    // An unexpected disconnect must fail the run instead of lowering the load.
    const receive=lab.receive.bind(lab)
    lab.receive=(p,e)=>{
      if(e.type==='close'&&ticking&&!signal.aborted)stop.abort(Error(p.name+': '+e.reason))
      // Server corrections during a fight. Arena entry and round resets are not fighting.
      if(e.type==='teleport'&&p.status==='Kampf'&&p.mode==='fight'){
        const c=corrections[p.kit]??={count:0,players:{}}
        c.count++
        const at=c.players[p.name]??={count:0}
        at.count++
        at.last=e.pos.map(round)
      }
      receive(p,e)
    }
    for(let i=0;i<o.clients;i++){
      const p=await lab.add({name:'Duel_'+(i+1),mode:'passive',ping:resolvePing(o.ping,i),jitter:o.jitter,loss:o.loss,...lineup(o.skill,i)},signal)
      await wait(()=>lobbyReady(p),()=>p.name+' lobby')
      p.original=inventory(p)
      const send=p.client.send
      p.client.send=(kind,...fields)=>{if(kind===1)attacks++;return send(kind,...fields)}
    }
    const roster=[...lab.players.values()]
    drive(performance.now())
    loop.enable()
    const begin=performance.now()
    deadline=Date.now()+o.minutes*60000
    const games=Promise.all(Array.from({length:pairs},(_,i)=>series(roster.slice(i*2,i*2+2),i)))
    games.catch(e=>stop.abort(e))
    let finished=false
    games.then(()=>{finished=true},()=>{})
    while(Date.now()<deadline&&!finished){
      await sleep(5000)
      let s
      try{s=await state()}catch(e){
        // Count a lost read, never hide it. The fights keep running.
        telemetryErrors++
        console.error('Dashboard read: '+(e.cause?.code||e.message))
        continue
      }
      const point=s.history.at(-1)
      await record({seconds:round((performance.now()-begin)/1000),fighting:roster.filter(p=>p.status==='Kampf').length,
        players:point.players,tps:point.tps,mspt:point.mspt,cpu:point.cpu,ram:point.ram,tick:s.profiler.tick,network:s.profiler.network,
        stages:s.profiler.stages,packets:s.profiler.packets.slice(0,8),queueMs:s.queueMs,alerts:s.profiler.alerts.map(a=>a.kind),
        attacks,ticks,driverLoopP99Ms:round(loop.percentile(99)/1e6)})
    }
    await games
    signal.throwIfAborted()
    for(const {check,level} of (await state()).moderation.levels)flags[check]=(flags[check]||0)+level
  }catch(e){
    error=signal.aborted?signal.reason:e
  }finally{
    ticking=false
    clearTimeout(timer)
    loop.disable()
    await lab.shutdown()
    await sandbox.stop()
    if(!o.keep&&!error&&sandbox.dir)await rm(sandbox.dir,{recursive:true,force:true,maxRetries:5}).catch(()=>{})
    else if(sandbox.dir)console.error('Server data: '+sandbox.dir)
  }
  const end={done:!error,error:error?.message,matches,forfeits,resets,kits:played,flags,telemetryErrors,corrections}
  await record(end)
  if(error)throw error
  return output
}

async function report(file){
  const {readFile}=await import('node:fs/promises')
  const result=summarize((await readFile(file,'utf8')).trim().split(/\r?\n/).map(l=>JSON.parse(l)))
  console.log(JSON.stringify(result,null,2))
  return result
}

if(process.argv[1]&&resolve(process.argv[1])===fileURLToPath(import.meta.url)){
  const {values:v,positionals}=parseArgs({allowPositionals:true,options:{run:{type:'boolean'},check:{type:'boolean'},'self-test':{type:'boolean'},keep:{type:'boolean'},
    ...Object.fromEntries(['clients','minutes','kit','ping','jitter','loss','skill','seed'].map(k=>[k,{type:'string'}]))}})
  if(v['self-test'])selfTest()
  else if((v.run||v.check)&&positionals.length===1){
    try{
      let file=positionals[0]
      if(v.run){
        assert(v.kit===undefined||kits.includes(v.kit),'Unknown kit')
        resolvePing(Number(v.ping??-1))
        assert([...skills,'mixed',undefined].includes(v.skill),'Unknown skill')
        file=await run(await realpath(file),{clients:bounded(v.clients??50,2,50),minutes:bounded(v.minutes??3,1,720),kit:v.kit,
          ping:Number(v.ping??-1),jitter:bounded(v.jitter??5,0,100),loss:bounded(v.loss??0,0,20),
          skill:v.skill??'mixed',seed:bounded(v.seed??1,0,4294967295),keep:v.keep})
      }
      const failed=regressions(await report(file))
      if(failed.length)throw Error('Regression: '+failed.join(', '))
    }catch(e){console.error(e.message);process.exitCode=1}
  }else console.log(usage)
}
