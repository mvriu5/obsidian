// Exercise a real workbench, template reset, Anvil round trip and void death.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {createServer} from 'node:net';
import {mkdtemp, writeFile, readFile, rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';

const exe=resolve(process.argv[2]??'obsidian-0.8.1.exe');
const listener=createServer();
listener.listen(0,'127.0.0.1');
await once(listener,'listening');
const port=listener.address().port;
await new Promise(done=>listener.close(done));
process.argv[2]=String(port);
process.argv[3]='256';
const {join:connect,until,clients}=await import('./core.mjs');
const {observe,vi}=await import('./items-test.mjs');
const cwd=await mkdtemp(join(tmpdir(),'obsidian-terrain-'));
let server,closed;
try {
  await writeFile(join(cwd,'obsidian.toml'),'port='+port+'\n[combat]\n');
  server=spawn(exe,[],{cwd,windowsHide:true});
  closed=once(server,'close');
  let log='';
  for(const s of [server.stdout,server.stderr]) s.on('data',d=>log+=d);
  const cmd = s=>server.stdin.write('obsidian '+s+'\n');
  await until(()=>log.includes('help for commands'),'ready');
  const c=await connect('CoreAlpha',false,observe);
  const listen=c.onPacket;
  let bench=false,dead=false;
  c.onPacket=(id,b)=>{
    listen(id,b);
    if(id===61 && b[0]===71 && b[1]===13)bench=true;
    if(id===70)dead=true;
  };
  cmd('give CoreAlpha crafting_table');
  await until(()=>c.slots[36]?.item===417,'crafting table');
  const send=(id,b)=>c.socket.write(c.packet(id,b));
  const click=(y,seq)=>{
    const data=Buffer.alloc(25);
    data.writeBigUInt64BE((9n<<38n)|(7n<<12n)|BigInt(y),1);
    data[9]=1; data.writeFloatBE(0.5,10);data.writeFloatBE(1,14);data.writeFloatBE(0.5,18);
    data[24]=seq;send(66,data);
  };
  click(63,1);
  await until(()=>c.acks.has(1)&&!c.slots[36].count,'placed crafting table');
  click(64,2);
  await until(()=>bench,'open 3x3 menu');
  send(19,vi(71));
  for (const command of ['template world map','create copy','reset copy map','export copy 0 0','create imported','import imported 0 0','create sky void','spawn sky 8 64 7','save'])cmd(command);
  await until(()=>log.includes('Saved worlds and plugins'),'snapshot');
  const state=JSON.parse(await readFile(join(cwd,'worlds','obsidian.json'),'utf8'));
  assert.equal(state.blocks.world.length,1,log);
  assert.deepEqual(state.blocks.copy,state.blocks.world,log);
  assert.deepEqual(state.blocks.imported,state.blocks.world,log);
  assert(state.void.includes('sky'));
  cmd('move CoreAlpha sky');
  await until(()=>c.teleports===2,'sky transfer');
  await delay(350);
  let y=64,v=0;
  for(let i=1;i<=128&&!dead;i++){
    const b=Buffer.alloc(25);
    if(i>34){v=(v-0.08)*0.98;y+=v;}
    b.writeDoubleBE(8+Math.min(i,36)*0.25);b.writeDoubleBE(y,8);b.writeDoubleBE(7,16);
    b[24]=Number(y===64);
    send(30,b);await delay(50);
  }
  await until(()=>dead,'void death');
  send(12,vi(0));
  await until(()=>c.teleports===3&&c.hp.at(-1)===20,'island respawn');
  console.log('PASS: workbench, templates, region export/import, saved spawn, void death and respawn');
}finally{
  for(const c of clients)c.socket.destroy();
  if(server){server.stdin.end('stop\n');const timer=setTimeout(()=>server.kill(),5000);await closed;clearTimeout(timer);}
  await rm(cwd,{recursive:true,maxRetries:3});
}
