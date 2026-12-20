// Local, disposable Java protocol workload. Never connects to an external server.
import { spawn, execFile } from 'node:child_process';
import { once } from 'node:events';
import { mkdtemp, realpath, rm, writeFile } from 'node:fs/promises';
import { createServer } from 'node:net';
import { cpus, tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { monitorEventLoopDelay, performance } from 'node:perf_hooks';
import { setTimeout as sleep } from 'node:timers/promises';
import { parseArgs, promisify } from 'node:util';
import assert from 'node:assert/strict';

const {values: opts, positionals: args} = parseArgs({allowPositionals:true, options:{
  clients:{type:'string'}, seconds:{type:'string'}, hz:{type:'string'},
  'stagger-ms':{type:'string'}, lobby:{type:'boolean'}, help:{type:'boolean'}
}});
if (opts.help) {
  console.log('node tools/load-test.mjs [exe] [--clients 10] [--seconds 30] [--hz 2] [--stagger-ms 100] [--lobby]');
  process.exit(0);
}
function number(key, fallback, min, max) {
  const n = Number(opts[key] ?? fallback);
  assert(Number.isInteger(n) && n >= min && n <= max, '--'+key+' must be '+min+'..'+max);
  return n;
}
assert(args.length <= 1, 'Expected one server executable');
const count = number('clients',10,2,512);
const duration = number('seconds',30,1,86400);
const hz = number('hz',2,1,20);
const stagger = number('stagger-ms',100,10,10000);
const lobby = Boolean(opts.lobby);
const exe = await realpath(resolve(args[0] ?? 'obsidian.exe'));
const listener = createServer();
listener.listen(0,'127.0.0.1');
await once(listener,'listening');
const port = listener.address().port;
await new Promise(done => listener.close(done));
process.argv[2] = String(port);
process.argv[3] = '256';
const {clients, join:login} = await import('./core.mjs');
const cwd = await mkdtemp(join(tmpdir(),'obsidian-load-'));
const now = () => performance.now();
const round = x => Math.round(x*100)/100;
const progress = (...args) => console.error(...args);
let server, closed, exited = false, sampler, fault, ending = false, measuring = false;
let log = '', started, sent = 0, received = 0, stalls = 0, corrections = 0;
const failures = [], sessions = [], stats = [], memory = [];
process.once('SIGINT', () => {fault=Error('Interrupted by operator')});
const loop = monitorEventLoopDelay({resolution:10});
const histogram = new Uint32Array(60001);
let matched = 0, slowest = 0;
function percentile(p) {
  if (!matched) return null;
  let left = Math.ceil(matched*p);
  for (let i=0; i<histogram.length; i++) if ((left-=histogram[i])<=0) return i/10;
}

// A persistent sampler avoids starting PowerShell on each sample. CPU is expressed
// in logical cores (100 percent = one busy core), memory in working-set MiB.
function monitor(pid) {
  if (process.platform==='win32') {
    const script = '$ErrorActionPreference="Stop";$p=Get-Process -Id '+pid+
      ';while($null -ne [Console]::ReadLine()){$p.Refresh();[Console]::WriteLine(("{0} {1}" -f $p.TotalProcessorTime.Ticks,$p.WorkingSet64))}';
    sampler = spawn('powershell.exe',['-NoProfile','-NonInteractive','-Command',script],{windowsHide:true});
    sampler.stdin.on('error',()=>{});
    sampler.stderr.on('data',d=>progress(String(d).trim()));
    sampler.on('error',e=>{fault=e});
    const lines = createInterface({input:sampler.stdout});
    return async () => {
      if (sampler.exitCode!==null) throw Error('CPU sampler stopped');
      const line = once(lines,'line',{signal:AbortSignal.timeout(6000)});
      sampler.stdin.write('sample\n');
      const [cpu,rss] = (await line)[0].trim().split(/\s+/).map(Number);
      assert(Number.isFinite(cpu) && rss>0,'Invalid Windows process counters');
      return {at:now(), cpuMs:cpu/10000, rssMiB:rss/1048576};
    };
  }
  return async () => {
    const {stdout} = await promisify(execFile)('ps',['-p',String(pid),'-o','time=,rss=']);
    const [time,rss] = stdout.trim().split(/\s+/);
    const parts = time.split('-');
    const seconds = parts.pop().split(':').reduce((n,s)=>n*60+Number(s),0) + Number(parts[0]??0)*86400;
    assert(Number.isFinite(seconds) && Number(rss)>0,'Invalid ps counters');
    return {at:now(), cpuMs:seconds*1000, rssMiB:Number(rss)/1024};
  };
}
function linesFromServer(line) {
  log = (log+line+'\n').slice(-4000);
  const m = /players=(\d+) packets=(\d+) tps=([\d.]+) mspt=([\d.]+)/.exec(line);
  if (m && started!==undefined) {
    const sample = {second:round((now()-started)/1000),players:+m[1],packets:+m[2],tps:+m[3],mspt:+m[4]};
    stats.push(sample);
    progress('stats',JSON.stringify(sample));
  }
}
async function waitFor(test, label, timeout=10000) {
  const deadline=now()+timeout;
  while(!test()) {
    if (fault) throw fault;
    if (exited || now()>deadline) throw Error('Missing '+label+'\n'+log);
    await sleep(20);
  }
}
function observe(c,index) {
  const name = 'Load'+index;
  c.uuid = Buffer.from('2673ab01000040008000000000000000','hex');
  c.uuid.writeUInt32BE(index+1,12);
  c.pending = new Map();
  c.sequence = 0;
  c.socket.once('close',()=>{
    c.left=true;
    if (!ending) failures.push({name,phase:started===undefined?'join':'run',
      reason:c.error?.message ?? 'socket closed'});
  });
  c.onPacket=(id,b)=>{
    if (id===74) {
      let i=0;
      while (b[i++]&128) {}
      c.base=[0,8,16].map(k=>b.readDoubleBE(i+k));
      if (measuring) corrections++;
    }
    if (!measuring || (id!==56 && id!==58)) return;
    received++;
    // Each observer times one sender. Entity IDs are VarInts; the final two
    // bytes are the quantized yaw and pitch for both relative packet shapes.
    const source=c.source;
    if (!source || b[0] !== (source.id<128 ? source.id : (source.id&127)|128)) return;
    let entity=0;
    for(let i=0;i<5;i++){
      entity|=(b[i]&127)<<(7*i);
      if(!(b[i]&128)) break;
    }
    if(entity!==source.id) return;
    const key=b.readUInt16BE(b.length-2);
    const t=source.pending.get(key);
    if (t===undefined) return;
    source.pending.delete(key);
    const ms=now()-t;
    histogram[Math.min(60000,Math.round(ms*10))]++;
    matched++;
    slowest=Math.max(slowest,ms);
  };
}
function move(c) {
  if (c.left || c.socket.destroyed) return;
  if (c.socket.writableLength>65536) {stalls++;return}
  const seq=c.sequence++;
  const yaw=seq&255, pitch=((seq>>>8)&63)-32;
  const key=(yaw<<8)|(pitch&255);
  const data=Buffer.alloc(33);
  data.writeDoubleBE(c.base[0]+(seq%2 ? -0.035 : 0.035));
  data.writeDoubleBE(c.base[1],8);
  data.writeDoubleBE(c.base[2],16);
  data.writeFloatBE(yaw*360/256,24);
  data.writeFloatBE(pitch*360/256,28);
  data[32]=1;
  if(c.pending.size>=256) c.pending.delete(c.pending.keys().next().value);
  c.pending.set(key,now());
  c.socket.write(c.packet(31,data));
  sent++;
}

const report = {exe, platform:process.platform,node:process.version,logicalCpus:cpus().length,
  clients:count,seconds:duration,hz,staggerMs:stagger,lobby,viewDistance:3,compression:256};
try {
  await writeFile(join(cwd,'obsidian.toml'),[
    'port='+port,'view_distance=3','local_admin=false','[network]','bind="127.0.0.1"',
    'online_mode=false','compression=256','max_players='+count,
    '[practice]','enabled='+lobby,'lobby='+lobby,'[combat]',''
  ].join('\n'));
  server=spawn(exe,[],{cwd,windowsHide:true});
  closed=once(server,'close').then(([code])=>{exited=true;return code});
  server.stdin.on('error',e=>{if(!ending) fault=e});
  for(const s of [server.stdout,server.stderr]) createInterface({input:s}).on('line',linesFromServer);
  await waitFor(()=>log.includes('help for commands'),'startup',30000);
  const sample=monitor(server.pid);
  const ramp=now();
  for(let i=0;i<count;i++){
    const t=now();
    const c=await login('Load'+i,false,c=>observe(c,i));
    sessions.push(c);
    if (i===0 && lobby) assert.deepEqual(c.base,[0.5,92,-17.5],'expected Practice lobby');
    if ((i+1)%25===0 || i+1===count) progress('joined',i+1,'/',count);
    if (i+1<count) await sleep(Math.max(0,stagger-(now()-t)));
    if (exited || failures.length || fault) throw fault ?? Error('Disconnected during ramp');
  }
  report.rampMs=round(now()-ramp);
  sessions.forEach((c,i)=>c.source=sessions[(i+count-1)%count]);
  await waitFor(()=>sessions.every(c=>c.peers.has(c.source.id)),'visibility of latency peers');
  // The server first publishes a complete five-second window after startup.
  await sleep(Math.max(0,5200-(now()-ramp)));
  if(failures.length) throw Error('Disconnected during warmup');
  memory.push(await sample());
  const before=sessions.reduce((sum,c)=>sum+c.socket.bytesRead,0);
  const period=1000/hz;
  started=now();
  sessions.forEach((c,i)=>c.due=started+period*i/count);
  const end=started+duration*1000;
  let nextSample=started+5000, pendingSample;
  loop.enable();
  measuring=true;
  while(now()<end && !exited && !fault && failures.length<count){
    const t=now();
    for(const c of sessions) if(t>=c.due){
      move(c);
      c.due+=period*(1+Math.floor((t-c.due)/period));
    }
    if(t>=nextSample && end-t>500){
      server.stdin.write('stats\n');
      if (!pendingSample) pendingSample=sample().then(s=>memory.push(s))
        .catch(e=>{fault=e}).finally(()=>{pendingSample=undefined});
      nextSample=t+5000;
    }
    await sleep(Math.min(10, Math.max(1,Math.floor(period/count))));
  }
  const elapsed=(now()-started)/1000;
  loop.disable();
  if (fault) throw fault;
  if(exited) throw Error('Server exited under load');
  const prev=stats.length;
  server.stdin.write('stats\n');
  await pendingSample;
  if(fault) throw fault;
  memory.push(await sample());
  await waitFor(()=>stats.length>prev,'server statistics');
  await sleep(250);
  measuring=false;
  memory.sort((a,b)=>a.at-b.at);
  const first=memory[0],last=memory.at(-1);
  const cpu=100*(last.cpuMs-first.cpuMs)/(last.at-first.at);
  const mean=key=>round(stats.reduce((n,s)=>n+s[key],0)/stats.length);
  Object.assign(report,{
    measuredSeconds:round(elapsed),sent,actualHz:round(sent/count/elapsed),stalls,received,corrections,
    bytesReceived:sessions.reduce((n,c)=>n+c.socket.bytesRead,0)-before,
    latencyMs:{matched,unmatched:sent-matched,p50:percentile(.5),p95:percentile(.95),p99:percentile(.99),max:round(slowest)},
    driverLoopP99Ms:round(loop.percentile(99)/1e6),cpuPercentOneCore:round(cpu),
    workingSetMiB:{first:round(first.rssMiB),last:round(last.rssMiB),sampledPeak:round(memory.reduce((n,s)=>Math.max(n,s.rssMiB),0))},
    meanTps:mean('tps'),meanMspt:mean('mspt'),stats
  });
  if(!matched || stats.at(-1).players!==count) process.exitCode=1;
} catch(e) {
  report.error=e.message;
  process.exitCode=1;
} finally {
  measuring=false;
  ending=true;
  loop.disable();
  sampler?.stdin.end();
  sampler?.kill();
  for(const c of clients) {c.left=true;c.socket.destroy()}
  if (server?.pid && !exited) {
    server.stdin.end('stop\n');
    const timer=setTimeout(()=>server.kill(),30000);
    report.exitCode=await closed.finally(()=>clearTimeout(timer));
    if(report.exitCode!==0) process.exitCode=1;
  }
  report.joined=sessions.length;
  report.disconnects=failures.length;
  report.failures=failures;
  if(failures.length) process.exitCode=1;
  console.log(JSON.stringify(report));
  await rm(cwd,{recursive:true,force:true,maxRetries:3});
}
