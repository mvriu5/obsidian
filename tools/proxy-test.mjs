// Usage: node tools/proxy-test.mjs <server> <velocity.jar> [java executable]
import {mkdtemp, writeFile, rm, mkdir} from 'node:fs/promises';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {createServer} from 'node:net';
import {randomBytes} from 'node:crypto';
import {setTimeout as wait} from 'node:timers/promises';
import assert from 'node:assert/strict';
const exe=resolve(process.argv[2]), jar=resolve(process.argv[3]), java=process.argv[4]||'java';
const host='127.0.0.1';
async function port(){
 const s=createServer();s.listen(0,host);await once(s,'listening');
 const p=s.address().port;s.close();await once(s,'close');return p;
}
const front=await port(), back=await port();
assert.notEqual(front,back);
const secret=randomBytes(32).toString('hex');
const folder=await mkdtemp(join(tmpdir(),'obsidian-proxy-'));
const server=join(folder,'server');
const processes=[];
function launch(path,args,options){
 const child=spawn(path,args,{windowsHide:true,...options});
 processes.push(child);
 child.log='';
 for(const stream of [child.stdout,child.stderr])stream.on('data',d=>child.log+=d);
 child.on('error',e=>child.log+=String(e));
 child.stdin.on('error',()=>{});
 return child;
}
async function ready(c,pattern){
 for(let i=0;i<650 && !pattern.test(c.log)&& c.exitCode===null;i++)await wait(50);
 assert(pattern.test(c.log),'startup failed');
}
process.argv[2]=String(front);
process.argv[3]='256';
const {clients,join:connect,until}=await import('./core.mjs');
try{
 await mkdir(server);
 await mkdir(join(folder,'plugins','bStats'),{recursive:true});
 await writeFile(join(folder,'plugins','bStats','config.txt'),'enabled=false\n');
 await mkdir(join(server,'plugins'));
 await writeFile(join(server,'obsidian.toml'),[
 'port = '+back,'local_admin = false','[network]','bind = "127.0.0.1"','online_mode = false','[combat]'].join('\n'));
 await writeFile(join(folder,'forwarding.secret'),secret);
 await writeFile(join(folder,'velocity.toml'),[
 'config-version = "2.9"','bind = "127.0.0.1:'+front+'"','online-mode = false',
 'force-key-authentication = false','player-info-forwarding-mode = "modern"',
 'forwarding-secret-file = "forwarding.secret"','[servers]','lobby = "127.0.0.1:'+back+'"',
 'try = ["lobby"]','[forced-hosts]','"localhost" = ["lobby"]','[advanced]','login-ratelimit = 0','compression-threshold = 256','[query]','enabled = false'].join('\n'));
 const backend=launch(exe,[],{cwd:server,env:{...process.env,OBSIDIAN_VELOCITY_SECRET:secret}});
 await ready(backend,/help for commands/);
 const proxy=launch(java,['-Xmx384m','-XX:ActiveProcessorCount=2','-jar',jar],{cwd:folder});
 await ready(proxy,/Done \(|Listening on/);
 const a=await connect('ProxyAlpha');
 const b=await connect('ProxyBravo');
 await until(()=>a.peers.has(b.id)&&b.peers.has(a.id),'mutual spawn');
 // The second connection must have delivered its ready packet before PvP.
 b.socket.write(b.packet(46));
 await until(()=>a.lastSwing===b.id,'swing through proxy');
 a.socket.write(a.hit(b));
 await until(()=>b.hp.at(-1)===19 && b.impulses>0,'PvP through proxy');
 console.log('PASS real Velocity forwarding, two joins, 49 chunks per player and melee');
} catch(error){
 for(const child of processes) console.error(child.log.slice(-2200).replaceAll(secret,'[secret]'));
 throw error;
} finally{
 for(const c of clients)c.socket.destroy();
 for(const child of processes.reverse()){
  if(child.exitCode!==null||!child.pid)continue;
  const done=once(child,'close');
  child.stdin.write((child===processes[0]&&processes.length>1?'shutdown':'stop')+'\n');
  const timeout=setTimeout(()=>child.kill(),5000);
  await done.finally(()=>clearTimeout(timeout));
 }
 await rm(folder,{recursive:true,force:true,maxRetries:4});
}
