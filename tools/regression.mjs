// Compare two completed loopback soak reports. Only --run starts binaries.
import assert from 'node:assert/strict'
import {readFile} from 'node:fs/promises'
import {createHash} from 'node:crypto'
import {spawn} from 'node:child_process'
import {fileURLToPath} from 'node:url'
import {platform,arch,cpus} from 'node:os'

const usage='node tools/regression.mjs <baseline.jsonl> <candidate.jsonl> | --run <baseline-exe> <candidate-exe> | --self-test'
const rules={
  tps:{relative:.03,absolute:.5,lower:true},
  mspt:{relative:.20,absolute:.5},
  p95:{relative:.20,absolute:.5},
  cpu:{relative:.25,absolute:2},
  ram:{relative:.15,absolute:32}
}
function median(values){
  const sorted=[...values].sort((a,b)=>a-b)
  return (sorted[Math.floor(sorted.length/2)]+sorted[Math.floor((sorted.length-1)/2)])/2
}
function parse(text){
  const rows=text.trim().split(/\r?\n/).map(line=>JSON.parse(line))
  const config=rows.shift(),status=rows.pop()
  for(const key of ['clients','hz','minutes'])assert(Number.isInteger(config[key])&&config[key]>0,'Bad workload')
  assert.equal(typeof config.lobby,'boolean')
  assert(status?.done===true&&status.samples===rows.length&&rows.length>=5,'Incomplete run')
  assert(rows.at(-1).seconds>=config.minutes*60-5,'Short run')
  const values={}
  for(const key of Object.keys(rules)){
    const readings=rows.map((row,i)=>{
      assert.equal(row.players,config.clients,'Client count changed')
      assert(row.seconds>(rows[i-1]?.seconds??0)&&row.sent>(rows[i-1]?.sent??0)&&row.received>(rows[i-1]?.received??0),'Workload stalled')
      const v=key==='p95'?row.tick?.p95:row[key]
      assert(Number.isFinite(v)&&v>=0,'Invalid '+key)
      return v
    })
    values[key]=median(readings)
  }
  return {config,values}
}
function compare(base,next){
  assert.deepEqual(next.config,base.config,'Incompatible workloads')
  return Object.entries(rules).map(([metric,rule])=>{
    const before=base.values[metric],after=next.values[metric]
    const loss=(after-before)*(rule.lower?-1:1)
    const allowance=Math.max(rule.absolute,before*rule.relative)
    return {metric,before,after,allowance,regression:loss>allowance}
  })
}
async function run(exe){
  const sha256=createHash('sha256').update(await readFile(exe)).digest('hex')
  const soak=fileURLToPath(new URL('./soak.mjs',import.meta.url))
  const args=[soak,'--run',exe,'--minutes','3','--clients','10','--hz','2']
  const result=await new Promise((resolve,reject)=>{
    const child=spawn(process.execPath,args,{windowsHide:true,stdio:['ignore','pipe','inherit']})
    let stdout=''
    child.stdout.on('data',data=>{stdout+=data})
    child.on('error',reject)
    child.on('close',code=>code===0?resolve(stdout.trim()):reject(Error('Soak failed '+code)))
  })
  console.log(JSON.stringify({exe,sha256,result}))
  return result
}
function selfTest(){
  const fixture=(cpu=5,clients=2)=>[
    {clients,hz:2,minutes:1,lobby:false},
    ...Array.from({length:6},(_,i)=>({players:clients,seconds:10*(i+1),sent:i+1,received:i+1,cpu,tps:20,mspt:1,tick:{p95:2},ram:64})),
    {done:true,samples:6}
  ].map(row=>JSON.stringify(row)).join('\n')
  const base=parse(fixture())
  assert(!compare(base,parse(fixture(6))).some(row=>row.regression))
  assert.deepEqual(compare(base,parse(fixture(10))).filter(row=>row.regression).map(row=>row.metric),['cpu'])
  assert.throws(()=>compare(base,parse(fixture(5,3))))
  assert.throws(()=>parse(fixture().replace('"done":true','"done":false')))
  assert.throws(()=>parse(fixture().replace('"p95":2','"p95":null')))
  assert.throws(()=>parse(fixture().replace('"received":1','"received":0')))
  console.log('Offline regression checks passed')
}
const args=process.argv.slice(2)
if(args[0]==='--self-test')selfTest()
else if(!args.length||args[0]==='--help')console.log(usage)
else{
  const live=args[0]==='--run'
  if(live)args.shift()
  assert.equal(args.length,2,usage)
  if(live)console.log(JSON.stringify({platform:platform(),arch:arch(),cpu:cpus()[0]?.model,threads:cpus().length,node:process.version}))
  const reports=[]
  for(const input of args)reports.push(parse(await readFile(live?await run(input):input,'utf8')))
  const results=compare(...reports)
  console.table(results)
  if(results.some(row=>row.regression))process.exitCode=1
}
