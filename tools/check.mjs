// Tests isolated server processes with disposable configuration. No account needed.
import {spawn} from 'node:child_process';
import {mkdtempSync, writeFileSync, mkdirSync, copyFileSync, rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {once} from 'node:events';
import {createServer} from 'node:net';
import assert from 'node:assert/strict';
import {setTimeout as delay} from 'node:timers/promises';
const exe=resolve(process.argv[2]??'obsidian-0.8.1.exe');
async function check(mode,compression){
 const reserve=createServer();reserve.listen(0,'127.0.0.1');await once(reserve,'listening');
 const port=reserve.address().port;reserve.close();await once(reserve,'close');
 const folder=mkdtempSync(join(tmpdir(),'obsidian-test-'));
 let child;
 try{
  mkdirSync(join(folder,'plugins'));
  const config='port = '+port+'\noperators=["CoreAlpha"]\n[network]\ncompression = '+compression+'\n[combat]\n';
  writeFileSync(join(folder,'obsidian.toml'),config);
  if(mode==='duel')copyFileSync('plugins/duel.wat.example',join(folder,'plugins/duel.wat'));
  let log,closed;
  async function start(){
   log='';
   child=spawn(exe,[],{cwd:folder,windowsHide:true});
   child.stdout.on('data',d=>log+=d);
   child.stderr.on('data',d=>log+=d);
   closed=once(child,'close');
   for(let i=0;i<200 && !log.includes('help for commands') && child.exitCode===null;i++)await delay(25);
   assert(log.includes('help for commands'),log);
  }
  async function stop(){
   child.stdin.write('stop\n');
   const killer=setTimeout(()=>child.kill(),5000);
   const [code]=await closed;clearTimeout(killer);assert.equal(code,0,log);
  }
  async function run(file,...args){
   const test=spawn(process.execPath,['tools/'+file+'.mjs',...args],{stdio:['ignore','inherit','inherit','ipc'],windowsHide:true,timeout:30000});
   if(['items-test','classic-test','fall-test','world-test'].includes(file)) test.on('message', line=>child.stdin.write('obsidian '+line+'\n'));
   const [code]=await once(test,'close');assert.equal(code,0,log);
  }
  await start();
  await run('status','127.0.0.1',port,779);
  if(mode==='world-test'){
   await run(mode,port,compression,'write');
   await stop();
   await start();
   await run(mode,port,compression,'read');
  } else await run(mode,port,compression===-1?'off':compression);
  if(mode==='core' && compression===256){
    process.argv[2]=String(port);
    process.argv[3]='256';
    const {join:connect,until,clients}=await import('./core.mjs');
    try {
      const a=await connect('WorldA');
      const b=await connect('WorldB');
      await until(()=>a.peers.has(b.id)&&b.peers.has(a.id),'initial visibility');
      child.stdin.write('create private\nmove WorldB private\n');
      await until(()=>a.peers.size===0 && b.peers.size===0 && b.teleports===2,'world isolation');
      await delay(100);
      a.socket.write(a.hit(b));
      await delay(100);
      assert.equal(b.hp.at(-1),20,'cross-world attack changed health');
      child.stdin.write('move WorldB world\nsword WorldA\n');
      await until(()=>a.sword&&a.peers.has(b.id)&&b.peers.has(a.id),'world return and inventory');
      await delay(100);
      a.socket.write(a.hit(b));
      await until(()=>b.hp.at(-1)===12,'sword after rejoin');
      const pos=Buffer.alloc(25);
      pos.writeDoubleBE(64,8);pos.writeDoubleBE(6.75,16);pos[24]=1;
      for (let x=8.25;x<=17;x+=0.25) {pos.writeDoubleBE(x);a.socket.write(a.packet(30,pos));await delay(50)}
      await until(()=>a.chunks.size===56,'crossing a chunk boundary');
      await delay(550);
      a.socket.write(a.hit(b));
      await delay(100);
      assert.equal(b.hp.at(-1),12,'out of reach attack');
      console.log('PASS: world separation, rejoin, sword, chunk streaming and reach');
    } finally {for(const c of clients)c.socket.destroy()}
  }
  child.stdin.write('create second\nworlds\nborder second 100\nremove second\nreload\nstats\n');
  for(let j=0;j<100&&!log.includes('mspt=');j++)await delay(25);
  assert(log.includes('Reloaded combat')&&log.includes('removed=true')&&log.includes('mspt='),log);
  writeFileSync(join(folder,'obsidian.toml'),config+'friction = -1\n');
  child.stdin.write('reload\n');
  for(let j=0;j<100&&!log.includes('Reload rejected');j++)await delay(25);
  assert(log.includes('Reload rejected'),log);
  await stop();
  console.log('PASS: console, reload, invalid config rejected, clean shutdown');
 }finally{
  if(child && child.exitCode===null && child.signalCode===null){child.kill();await once(child,'close')}
  rmSync(folder,{recursive:true,force:true,maxRetries:3});
 }
}
await check('classic-test',256);
await check('fall-test',256);
await check('core',256);
await check('core',-1);
await check('duel',256);
await check('v03',256);
await check('items-test',256);
await check('world-test',256);

