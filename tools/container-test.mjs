// Exercise a single chest, furnace, anvil and relative movement on protocol 779.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {createServer} from 'node:net';
import {mkdtemp,writeFile,rm,readFile} from 'node:fs/promises';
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
const {observe,vi,position,floats}=await import('./items-test.mjs');
const cwd=await mkdtemp(join(tmpdir(),'obsidian-containers-'));
let server,closed,log='';
try {
  await writeFile(join(cwd,'obsidian.toml'),'port='+port+'\n[combat]\n');
  server=spawn(exe,[],{cwd,windowsHide:true});
  closed=once(server,'close');
  for(const s of [server.stdout,server.stderr]) s.on('data',d=>log+=d);
  const cmd=s=>server.stdin.write('obsidian '+s+'\n');
  await until(()=>log.includes('help for commands'),'ready');
  const c=await connect('CoreBravo',false,observe);
  const listen=c.onPacket;
  let kind,slots=[],state,seq=0,relative=false,rot=false;
  c.onPacket=(id,b)=>{
    listen(id,b);
    if(id===56)relative=true;
    if(id===58)rot=true;
    if(id===61 && b[0]===73)kind=b[1];
    if(id!==19||b[0]!==73)return;
    let i=1;
    function num(){
      let n=0;
      for(let bits=0;bits<35;bits+=7){
        const x=b.readUInt8(i++);
        n|=(x&127)<<bits;
        if(x<128)return n;
      }
      throw Error('bad int');
    }
    state=num();
    slots=Array.from({length:num()},()=>{
      const count=num();
      if(!count)return 0;
      const item=num();
      assert.equal(num(),0);assert.equal(num(),0);
      return item;
    });
    assert.equal(num(),0);
    assert.equal(i,b.length);
  };
  const b=await connect('Walker');
  const pos=Buffer.alloc(25);
  pos.writeDoubleBE(8.15);pos.writeDoubleBE(64,8);pos.writeDoubleBE(9.25,16);pos[24]=1;
  b.socket.write(b.packet(30,pos));
  b.socket.write(b.packet(32,floats(10,0),vi(1)));
  await until(()=>relative&&rot,'relative movement');
  const send=(id,...parts)=>c.socket.write(c.packet(id,...parts));
  async function click(x,y,z){
    send(66,vi(0),position(x,y,z),vi(1),floats(.5,1,.5),Buffer.from([0,0]),vi(++seq));
    await until(()=>c.acks.has(seq),'block ack '+seq);
  }
  async function give(name,item,slot=36){
    cmd('give CoreBravo '+name);
    await until(()=>c.slots[slot]?.item===item,'grant '+name);
  }
  async function place(x,z,name,item){
    await give(name,item);
    await click(x,63,z);
    await until(()=>!c.slots[36].count,'place '+name);
  }
  async function open(x,z,type){
    kind=undefined;slots=[];
    await click(x,64,z);
    await until(()=>kind===type&&slots.length>0,'open '+type);
    assert.equal(slots.length,type===2?63:39);
  }
  async function close(){
    const menus=c.menus;
    send(19,vi(73));
    await until(()=>c.menus>menus,'close');
  }
  function shift(slot){
    send(18,vi(73),vi(state),Buffer.from([0,slot,0,1,0,0]));
  }
  await place(9,7,'chest',416);
  await place(7,5,'furnace',419);
  await place(6,7,'anvil',570);
  await give('stone',1);
  await open(9,7,2);
  shift(54);
  await until(()=>slots[0]===1&&slots[54]===0,'deposit');
  await close();
  await open(9,7,2);
  assert.equal(slots[0],1);
  await close();
  await give('sand',100);
  await give('coal',1033,37);
  await open(7,5,15);
  shift(30);
  await until(()=>slots[0]===100,'furnace input');
  shift(31);
  await until(()=>slots[31]===0,'furnace fuel');
  await delay(3500);
  await until(()=>slots[2]===243,'smelt glass');
  await close();
  await open(6,7,9);
  await close();
  cmd('save');
  await until(()=>log.includes('Saved worlds and plugins'),'save');
  const save=await readFile(join(cwd,'worlds','containers.json'),'utf8');
  assert(save.includes('stone')&&save.includes('glass'));
  console.log('PASS relative moves, chest deposit, furnace smelt, anvil menu and persistence');
} catch(error){console.error(log);throw error}
finally{
  for(const c of clients)c.socket.destroy();
  if(server){server.stdin.end('stop\n');const timer=setTimeout(()=>server.kill(),5000);await closed;clearTimeout(timer);}
  await rm(cwd,{recursive:true,maxRetries:3});
}
