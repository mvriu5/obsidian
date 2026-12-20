// Local matrix driver. Without --run this file never starts a server.
import {spawn} from 'node:child_process'
import {createHash} from 'node:crypto'
import {createReadStream} from 'node:fs'
import {mkdtemp,readFile,realpath,writeFile} from 'node:fs/promises'
import {cpus,platform,arch,totalmem,freemem} from 'node:os'
import {basename,join,resolve} from 'node:path'
import {fileURLToPath} from 'node:url'
import {parseArgs} from 'node:util'
import assert from 'node:assert/strict'

const usage='node tools/benchmark.mjs --plan | --self-test | --run <exe> [--suite matrix|soak|all] [--clients 25|50|100|250|500] | --summarize <run.jsonl> | --compare <obsidian.jsonl> <paper.jsonl>'
const {values,positionals}=parseArgs({allowPositionals:true,options:{
  run:{type:'boolean'},plan:{type:'boolean'},compare:{type:'boolean'},summarize:{type:'boolean'},
  'self-test':{type:'boolean'},help:{type:'boolean'},suite:{type:'string'},clients:{type:'string'}
}})
const sizes=[25,50,100,250,500]
const workload={hz:2,scenario:'rotation-v2',lobby:false,viewDistance:3,compression:256,protocol:779}
function schedule(suite,clients){
  assert(['all','matrix','soak'].includes(suite),'Unknown suite')
  if(clients!==undefined)assert(suite==='matrix'&&sizes.includes(+clients),'Use --clients only with matrix and a supported size')
  const rows=suite==='soak'?[]:sizes.filter(n=>clients===undefined||n===+clients).map(clients=>({...workload,clients,minutes:3}))
  if(suite!=='matrix')rows.push({...workload,clients:100,minutes:180})
  return rows
}
function summarize(text){
  const rows=text.trim().split(/\r?\n/).map(line=>JSON.parse(line))
  const config=rows.shift(),status=rows.pop()
  const {implementation='Obsidian',build,...settings}=config
  const {minutes,clients,...fixed}=settings
  assert.deepEqual(fixed,workload,'Different workload')
  assert(Number.isInteger(minutes)&&minutes>=1&&minutes<=1440&&Number.isInteger(clients)&&clients>=2&&clients<=500)
  assert(status?.done===true&&status.samples===rows.length&&status.disconnects===0,'Failed or incomplete run')
  assert(rows.length>=5&&rows.at(-1).seconds>=minutes*60-3&&rows.at(-1).seconds<=minutes*60+10,'Missing time coverage')
  const samples={tps:[],mspt:[],cpu:[],ram:[],p95:[],peak:[]}
  let previous={seconds:0,sent:0,bytes:0,received:0,latencyMs:{matched:0}}
  for(const row of rows){
    assert(row.players===clients&&row.disconnects===0,'Disconnected client')
    assert(row.seconds>previous.seconds&&row.seconds-previous.seconds<=20,'Measurement gap')
    assert(row.sent>previous.sent&&row.received>previous.received&&row.bytes>previous.bytes&&row.latencyMs.matched>previous.latencyMs.matched&&row.latencyMs.matched<=row.sent,'Traffic stalled')
    assert(row.latencyMs.p50<=row.latencyMs.p95&&row.latencyMs.p95<=row.latencyMs.p99,'Invalid latency percentiles')
    const required=[row.sent,row.bytes,row.received,row.driverLoopP99Ms,row.corrections,row.latencyMs.p50,row.latencyMs.p95,row.latencyMs.p99,row.tps,row.mspt,row.cpu,row.ram,row.tick?.p95,row.tick?.peak]
    assert(required.every(n=>Number.isFinite(n)&&n>=0)&&row.cpu<=100&&row.ram>0,'Invalid metrics')
    for(const k of Object.keys(samples))samples[k].push(row[k]??row.tick[k])
    previous=row
  }
  const last=rows.at(-1),mean=k=>samples[k].reduce((a,b)=>a+b,0)/rows.length
  const actualHz=last.sent/last.seconds/clients,matchRate=last.latencyMs.matched/last.sent
  const reasons=[]
  if(Math.abs(actualHz-settings.hz)>settings.hz*.05)reasons.push('driver-rate')
  if(last.driverLoopP99Ms>100)reasons.push('driver-loop')
  if(matchRate<.95)reasons.push('missing-relays')
  const metrics={meanTps:mean('tps'),minTps:Math.min(...samples.tps),meanMspt:mean('mspt'),
    worstTickP95Ms:Math.max(...samples.p95),peakTickMs:Math.max(...samples.peak),
    cpuMeanPct:mean('cpu'),cpuPeakPct:Math.max(...samples.cpu),
    ramMeanMiB:mean('ram'),ramPeakMiB:Math.max(...samples.ram),ramDeltaMiB:last.ram-rows[0].ram,
    wireMiBps:last.bytes/1048576/last.seconds,relayP50Ms:last.latencyMs.p50,relayP95Ms:last.latencyMs.p95,relayP99Ms:last.latencyMs.p99,
    driverP99Ms:last.driverLoopP99Ms,actualHz,matchRate,corrections:last.corrections,disconnects:status.disconnects}
  return {implementation,build:build??last.version,settings,samples:rows.length,reasons,metrics}
}
function compare(a,b){
  assert.deepEqual(a.settings,b.settings,'Different benchmark settings')
  assert(a.implementation==='Obsidian'&&b.implementation==='Paper'&&typeof b.build==='string'&&b.build.trim(),'Expected Paper metadata')
  assert(!a.reasons.length&&!b.reasons.length,'Unreliable benchmark driver')
  return Object.keys(a.metrics).map(metric=>({metric,Obsidian:a.metrics[metric],Paper:b.metrics[metric]}))
}
async function hash(file){
  const h=createHash('sha256')
  for await(const bytes of createReadStream(file))h.update(bytes)
  return h.digest('hex')
}
const driver=fileURLToPath(new URL('./soak.mjs',import.meta.url))
const read=async file=>summarize(await readFile(file,'utf8'))
let stopped=false,active
function interrupt(){stopped=true;if(active&&active.exitCode===null)active.send?.('stop',()=>{})}
async function stage(exe,cwd,settings){
  let output=''
  const args=[driver,'--run',exe,'--minutes',String(settings.minutes),'--clients',String(settings.clients),'--hz',String(settings.hz)]
  const code=await new Promise((done,reject)=>{
    const child=spawn(process.execPath,args,{cwd,windowsHide:true,stdio:['ignore','pipe','inherit','ipc']})
    active=child
    child.stdout.on('data',chunk=>{output+=chunk})
    child.once('error',reject)
    child.once('close',code=>{active=undefined;done(code)})
  })
  const file=basename(output.trim())
  assert(/^soak-\d+-\d+\.jsonl$/.test(file),'Missing report')
  assert.equal(code,0,'Failed stage in '+file)
  const result=await read(join(cwd,file))
  assert.deepEqual(result.settings,settings)
  return {...result,file,sha256:await hash(join(cwd,file))}
}
async function run(exe,plan){
  const cpu=cpus()
  const info={format:1,started:new Date().toISOString(),node:process.version,platform:platform(),arch:arch(),cpu:cpu[0]?.model,threads:cpu.length,
    ramBytes:totalmem(),availableBytes:freemem(),binary:await hash(exe),driver:await hash(driver),core:await hash(fileURLToPath(new URL('./core.mjs',import.meta.url))),plan}
  const cwd=await mkdtemp(resolve('benchmark-'))
  console.log(cwd)
  const json=(name,value)=>writeFile(join(cwd,name),JSON.stringify(value,null,2)+'\n',{flag:'wx'})
  await json('plan.json',info)
  process.on('SIGINT',interrupt)
  process.on('SIGTERM',interrupt)
  const results=[]
  let error
  try{
    for(const settings of plan){
      assert(!stopped,'Interrupted')
      assert.equal(await hash(exe),info.binary,'Server binary changed')
      console.error('Measuring',settings.clients,'clients for',settings.minutes,'minutes')
      const row=await stage(exe,cwd,settings)
      results.push(row)
      await json(settings.clients+'-'+settings.minutes+'.json',row)
      console.table(row.metrics)
      assert(!stopped,'Interrupted')
      assert(!row.reasons.length,'Unreliable measurement: '+row.reasons.join(', '))
    }
  }catch(e){error=e.message;process.exitCode=1;console.error(error)}
  await json('summary.json',{done:!error,error,results,ended:new Date().toISOString()})
}
function selfTest(){
  assert.deepEqual(schedule('all').map(r=>r.clients),[25,50,100,250,500,100])
  assert.equal(schedule('soak')[0].minutes,180)
  assert.throws(()=>schedule('matrix','51'))
  const fixture=(meta={},extra={})=>[
    {...workload,clients:25,minutes:1,...meta},
    ...Array.from({length:6},(_,i)=>({seconds:10*(i+1),players:25,disconnects:0,sent:500*(i+1),received:12000*(i+1),bytes:1048576*(i+1),
      latencyMs:{matched:500*(i+1),p50:1,p95:3,p99:6},driverLoopP99Ms:11,corrections:0,tps:20,mspt:2,cpu:8,ram:95+i,tick:{p95:3,peak:5},...extra})),
    {done:true,samples:6,disconnects:0}
  ].map(row=>JSON.stringify(row)).join('\n')
  const a=summarize(fixture()),b=summarize(fixture({implementation:'Paper',build:'test-only'}))
  assert.equal(a.metrics.ramDeltaMiB,5)
  assert.equal(a.metrics.wireMiBps,.1)
  assert.equal(compare(a,b)[0].Paper,20)
  assert.throws(()=>compare(a,a))
  assert.throws(()=>summarize(fixture({hz:3})))
  assert.throws(()=>summarize(fixture({},{ram:null})))
  assert.throws(()=>summarize(fixture({},{disconnects:1})))
  assert.throws(()=>compare(summarize(fixture({},{driverLoopP99Ms:111})),b))
  assert.throws(()=>summarize(fixture().replace('"done":true','"done":false')))
  console.log('Offline matrix checks passed')
}
const flags=['run','self-test','plan','summarize','compare'].filter(k=>values[k])
if(!flags.length||values.help)console.log(usage)
else{
  assert.equal(flags.length,1,usage)
  const mode=flags[0]
  assert.equal(positionals.length,{run:1,compare:2,summarize:1}[mode]??0,usage)
  if(mode==='self-test')selfTest()
  else if(mode==='compare')console.table(compare(...await Promise.all(positionals.map(read))))
  else if(mode==='summarize')console.log(JSON.stringify(await read(positionals[0]),null,2))
  else{
    const plan=schedule(values.suite??'matrix',values.clients)
    if(mode==='plan')console.table(plan)
    else await run(await realpath(positionals[0]),plan)
  }
}
