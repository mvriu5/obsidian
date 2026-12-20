// Explicitly opted-in, loopback-only soak. No arguments or --self-test never start a server.
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtemp, realpath, rm, writeFile, appendFile } from 'node:fs/promises';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { monitorEventLoopDelay } from 'node:perf_hooks';
import { setTimeout as sleep } from 'node:timers/promises';
import { parseArgs } from 'node:util';
import assert from 'node:assert/strict';

const host = '127.0.0.1';
const usage = 'node tools/soak.mjs --run <exe> [--minutes 120] [--clients 10] [--hz 2] [--lobby]';
const {values, positionals} = parseArgs({allowPositionals:true, options:{
  run:{type:'boolean'}, lobby:{type:'boolean'}, minutes:{type:'string'},
  clients:{type:'string'}, hz:{type:'string'}, help:{type:'boolean'}, 'self-test':{type:'boolean'}
}});

function bounded(raw, min, max) {
  const value = Number(raw);
  assert(Number.isInteger(value) && value >= min && value <= max, 'Expected '+min+'..'+max);
  return value;
}

function extract(state, previous, count) {
  const point = state.history?.at(-1);
  assert(point && point.t > previous, 'Stale dashboard data');
  assert.equal(point.players, count, 'Unexpected number of sessions');
  const {t, players, tps, mspt, cpu, ram, packets} = point;
  assert([t,tps,mspt,cpu,ram,packets].every(Number.isFinite), 'Incomplete process metrics');
  const {tick, network, growthMiB, alerts} = state.profiler;
  assert(tick?.count > 0 && Number.isFinite(network?.inPps), 'Missing tick or input metrics');
  return {t,players,tps,mspt,cpu,ram,packets,tick,network,growthMiB,alerts:alerts.map(a=>a.kind),version:state.version};
}

// Time one peer per client. All other movements still contribute to traffic.
const histogram=new Uint32Array(60001);
let matched=0, latencyMax=0;
const loop=monitorEventLoopDelay({resolution:10});
function observe(source,body,now){
  if(!source || body[0]!==((source.id&127)|(source.id>=128?128:0)))return;
  let id=0;
  for(let i=0;i<5;i++){
    id|=(body[i]&127)<<(7*i);
    if(!(body[i]&128))break;
  }
  if(id!==source.id)return;
  const key=body.readUInt16BE(body.length-2);
  const start=source.sentAt.get(key);
  if(start==null)return;
  source.sentAt.delete(key);
  const elapsed=(now??performance.now())-start;
  histogram[Math.min(60000,Math.round(elapsed*10))]++;
  matched++;
  latencyMax=Math.max(latencyMax,elapsed);
}
function latency(fraction){
  if(!matched)return null;
  let left=Math.ceil(matched*fraction);
  for(let i=0;i<histogram.length;i++)if((left-=histogram[i])<=0)return i/10;
}
function wire(clients){
  return clients.reduce((sum,c)=>sum+c.socket.bytesRead+c.socket.bytesWritten,0);
}
function move(client, step) {
  const data = Buffer.alloc(33);
  client.base.forEach((v,i)=>data.writeDoubleBE(v,8*i));
  const yaw=(step*7)&255,pitch=((step>>>8)&63)-32;
  data.writeFloatBE(yaw*360/256,24);
  data.writeFloatBE(pitch*360/256,28);
  data[32] = 1;
  if(client.sentAt.size>=256)client.sentAt.delete(client.sentAt.keys().next().value);
  client.sentAt.set((yaw<<8)|(pitch&255),performance.now());
  return client.packet(31,data);
}

if (values['self-test']) {
  assert.throws(()=>bounded(0,1,20));
  assert.throws(()=>bounded('100.1',1,20));
  assert.equal(bounded('10',1,20),10);
  const state = {token:'secret', history:[{t:20,players:4,tps:20,mspt:1,cpu:1,ram:33,packets:10}],
    profiler:{tick:{count:20},network:{inPps:4},alerts:[]}};
  assert.throws(()=>extract(state,20,4));
  assert.throws(()=>extract(state,10,5));
  assert(!JSON.stringify(extract(state,10,4)).includes('secret'));
  const peer={id:129,base:[5,64,5],sentAt:new Map(),packet:(_,v)=>v};
  const data = move(peer,2);
  assert.equal(data.readDoubleBE(8),64);
  assert.equal(data.readFloatBE(24),14*360/256);
  assert.equal(data.readFloatBE(28),-45);
  peer.sentAt.set(0x0ee0,100);
  observe(peer,Buffer.from([129,1,1,14,224]),112.3);
  observe(peer,Buffer.from([129,1,1,14,224]),122.3);
  assert.equal(matched,1);
  assert.equal(latency(.95),12.3);
  console.log('Offline soak checks passed');
  process.exit(0);
}
if (!values.run || values.help) {
  console.log(usage);
  process.exit(0);
}
assert(positionals.length===1,usage);
const minutes = bounded(values.minutes ?? 120,1,1440);
const clients = bounded(values.clients ?? 10,2,500);
const hz = bounded(values.hz ?? 2,1,10);
const lobby = Boolean(values.lobby);
const exe = await realpath(resolve(positionals[0]));
async function freePort(except) {
  for (;;) {
    const listener = createServer().listen(0,host);
    await once(listener,'listening');
    const port = listener.address().port;
    await new Promise(done=>listener.close(done));
    if (port!==except) return port;
  }
}
const port = await freePort();
const dashboard = await freePort(port);
process.argv[2] = String(port);
process.argv[3] = '256';
const core = await import('./core.mjs');
const output = resolve('soak-'+Date.now()+'-'+process.pid+'.jsonl');
const config = {minutes,clients,hz,lobby,scenario:'rotation-v2',viewDistance:3,compression:256,protocol:779};
await writeFile(output,JSON.stringify(config)+'\n',{flag:'wx'});
console.log(output);
const record = data => appendFile(output,JSON.stringify(data)+'\n');
const cwd = await mkdtemp(join(tmpdir(),'obsidian-soak-'));
const origin = 'http://'+host+':'+dashboard;
let child, closed, timer, error, ready=false, stopping=false;
let sent=0, received=0, lines=0, warnings=0, sequence=0, samples=0;
let corrections=0,disconnects=0,telemetryRetries=0;
async function telemetry(){
  // Retry only transient reads. Invalid samples and application errors still fail.
  for(let attempt=0;;attempt++){
    let response
    try {
      response=await fetch(origin+'/api/state',{signal:AbortSignal.timeout(2000),redirect:'error'})
      if(response.ok)return await response.json()
      await response.body?.cancel()
    } catch(e) {
      check()
      if(e instanceof SyntaxError||attempt>=2)throw Error('Dashboard read: '+(e.cause?.code||e.message))
      console.error('Retrying telemetry:',e.cause?.code||e.message)
    }
    if(response&&!response.ok&&(response.status!==503||attempt>=2))throw Error('Dashboard HTTP '+response.status)
    telemetryRetries++
    await wait(150*(attempt+1))
  }
}
const interrupt = ()=>{ error ??= Error('Interrupted'); };
process.on('SIGINT',interrupt);
process.on('SIGTERM',interrupt);
if(process.send){
  process.on('message',m=>{if(m==='stop')interrupt()});
  process.once('disconnect',interrupt);
  process.channel.unref();
}
function check() {
  if (error) throw error;
  for (const c of core.clients) if (c.error) throw c.error;
}
async function wait(ms) {
  const until=performance.now()+ms;
  do {
    check();
    await sleep(Math.min(100,Math.max(1,until-performance.now())));
  } while (performance.now()<until);
  check();
}
try {
  const env = {...process.env};
  for (const key of Object.keys(env)) if (/^OBSIDIAN_/i.test(key)) delete env[key];
  await writeFile(join(cwd,'obsidian.toml'),[
    'port='+port,'view_distance=3','local_admin=false','[network]','bind="127.0.0.1"',
    'dashboard_port='+dashboard,'online_mode=false','compression=256','max_players='+clients,
    '[practice]','enabled='+lobby,'lobby='+lobby,'[combat]',''
  ].join('\n'));
  child = spawn(exe,[],{cwd,env,windowsHide:true});
  closed = new Promise(done=>child.once('close',code=>{
    if (!stopping) error ??= Error('Early exit '+code);
    done(code);
  }));
  child.on('error',e=>{error ??= e});
  child.stdin.on('error',e=>{if (!stopping) error ??= e});
  for (const input of [child.stdout,child.stderr]) {
    createInterface({input}).on('line',line=>{
      lines++;
      if (/warn|error|panic/i.test(line)) warnings++;
      if (line.includes('Dashboard  '+origin)) ready=true;
    });
  }
  const startup = performance.now()+30000;
  while (!ready) {
    if (performance.now()>startup) throw Error('Dashboard startup timeout');
    await wait(100);
  }
  for (let i=0;i<clients;i++) {
    await core.join('Soak'+i,false,c=>{
      c.uuid=Buffer.from('2673ab01000040008000000000000000','hex');
      c.uuid.writeUInt32BE(i+1,12);
      c.sentAt=new Map();
      c.socket.once('close',()=>{if(!stopping)disconnects++});
      c.onPacket=(id,b)=>{
        if (id===74) {
          if(sequence)corrections++;
          let offset=0;
          while(b[offset++]&128) {}
          c.base=[0,8,16].map(k=>b.readDoubleBE(offset+k));
        }
        if (id===56 || id===58) {received++;observe(c.source,b)}
      };
    });
    await wait(120);
  }
  core.clients.forEach((c,i)=>c.source=core.clients[(i+clients-1)%clients]);
  await core.until(()=>core.clients.every(c=>c.peers.has(c.source.id)),'visibility of latency peers');
  timer = setInterval(()=>{
    if (error) return;
    sequence++;
    for (const c of core.clients) {
      if (c.socket.writableLength>65536) { error=Error('Client write backlog'); return; }
      c.socket.write(move(c,sequence));
      sent++;
    }
  },1000/hz);
  await wait(6500);
  for(const c of core.clients)c.sentAt.clear();
  histogram.fill(0);
  latencyMax=matched=sent=received=corrections=0;
  loop.enable();
  const initialBytes=wire(core.clients);
  const start=performance.now(), end=start+minutes*60000;
  let previous=0, prevReceived=received,prevMatched=0;
  while (performance.now()+2500<end) {
    await wait(Math.min(10000,end-performance.now()));
    const row=extract(await telemetry(),previous,clients);
    previous=row.t;
    const seconds=(performance.now()-start)/1000;
    await record({...row,telemetryRetries,seconds,sent,received,lines,warnings,corrections,disconnects,
      actualHz:sent/clients/seconds,bytes:wire(core.clients)-initialBytes,driverLoopP99Ms:loop.percentile(99)/1e6,
      latencyMs:{matched,p50:latency(.5),p95:latency(.95),p99:latency(.99),max:latencyMax}});
    samples++;
    assert(received>prevReceived,'No movement relayed');
    assert(matched>prevMatched,'No timed peer rotations');
    prevMatched=matched;
    prevReceived=received;
    check();
  }
  await wait(Math.max(0,end-performance.now()));
  assert(samples>0,"No metrics");
} catch (e) {
  error ??= e;
} finally {
  loop.disable();
  clearInterval(timer);
  stopping=true;
  for (const c of core.clients) c.socket.destroy();
  if (child?.pid) {
    if (child.exitCode===null) child.stdin.end('stop\n');
    const kill=setTimeout(()=>{error ??= Error('Shutdown timeout');child.kill()},15000);
    const code=await closed;
    clearTimeout(kill);
    if (code!==0) error ??= Error('Exit '+code);
  }
  await rm(cwd,{recursive:true,force:true,maxRetries:3}).catch(e=>{error ??= e});
  await record({done:!error,samples,error:error?.message,telemetryRetries,lines,warnings,disconnects});
  if (error) {console.error(error.message);process.exitCode=1}
}
