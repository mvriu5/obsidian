// Explicitly opted-in, loopback-only soak. No arguments or --self-test never start a server.
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtemp, realpath, rm, writeFile, appendFile } from 'node:fs/promises';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline';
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
  return {t,players,tps,mspt,cpu,ram,packets,tick,network,growthMiB,alerts:alerts.map(a=>a.kind)};
}

function move(client, step) {
  const data = Buffer.alloc(33);
  client.base.forEach((v,i)=>data.writeDoubleBE(v,8*i));
  data.writeFloatBE((step*7)%360,24);
  data[32] = 1;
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
  const data = move({base:[5,64,5],packet:(_,v)=>v},2);
  assert.equal(data.readDoubleBE(8),64);
  assert.equal(data.readFloatBE(24),14);
  console.log('Offline soak checks passed');
  process.exit(0);
}
if (!values.run || values.help) {
  console.log(usage);
  process.exit(0);
}
assert(positionals.length===1,usage);
const minutes = bounded(values.minutes ?? 120,1,1440);
const clients = bounded(values.clients ?? 10,2,128);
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
const config = {minutes,clients,hz,lobby};
await writeFile(output,JSON.stringify(config)+'\n',{flag:'wx'});
console.log(output);
const record = data => appendFile(output,JSON.stringify(data)+'\n');
const cwd = await mkdtemp(join(tmpdir(),'obsidian-soak-'));
const origin = 'http://'+host+':'+dashboard;
let child, closed, timer, error, ready=false, stopping=false;
let sent=0, received=0, lines=0, warnings=0, sequence=0, samples=0;
const interrupt = ()=>{ error ??= Error('Interrupted'); };
process.on('SIGINT',interrupt);
process.on('SIGTERM',interrupt);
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
      c.onPacket=(id,b)=>{
        if (id===74) {
          let offset=0;
          while(b[offset++]&128) {}
          c.base=[0,8,16].map(k=>b.readDoubleBE(offset+k));
        }
        if (id===56 || id===58) received++;
      };
    });
    await wait(120);
  }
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
  const start=performance.now(), end=start+minutes*60000;
  let previous=0, prevReceived=received;
  while (performance.now()+2500<end) {
    await wait(Math.min(10000,end-performance.now()));
    const response=await fetch(origin+'/api/state',{signal:AbortSignal.timeout(5000),redirect:'error'});
    assert(response.ok,'Dashboard HTTP '+response.status);
    const row=extract(await response.json(),previous,clients);
    previous=row.t;
    await record({...row,seconds:Math.round((performance.now()-start)/1000),sent,received,lines,warnings});
    samples++;
    assert(received>prevReceived,'No movement relayed');
    prevReceived=received;
    check();
  }
  await wait(Math.max(0,end-performance.now()));
  assert(samples>0,"No metrics");
} catch (e) {
  error ??= e;
} finally {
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
  await record({done:!error,samples,error:error?.message,lines,warnings});
  if (error) {console.error(error.message);process.exitCode=1}
}
