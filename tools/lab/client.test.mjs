// In-memory protocol fixtures only. No clients or server are started.
import test from 'node:test';
import assert from 'node:assert/strict';
import { Session, identity, Link } from './client.mjs';
import { vi, str, Frames, Reader } from './codec.mjs';
import { update } from './rules.mjs';

const join=(...fields)=>Buffer.concat(fields);
const xyz=(...values)=>{
  const data=Buffer.alloc(24);
  values.forEach((v,i)=>data.writeDoubleBE(v,8*i));
  return data;
};

test('offline identities are stable and distinct',()=>{
  assert.deepEqual(identity('Lab_A'),identity('lab_a'));
  assert.notDeepEqual(identity('Lab_A'),identity('Lab_B'));
  assert.equal(identity('Lab_A').length,16);
});

test('framing handles fragmented input and a compression change mid-read',()=>{
  const send=new Frames(), receive=new Frames(), packets=[];
  const login=send.encode(2,Buffer.alloc(140));
  send.threshold=10;
  const stream=join(login,send.encode(3),send.encode(47,Buffer.alloc(300)));
  function accept(id,b) {
    packets.push([id,b.length]);
    if(id===2) receive.threshold=10;
  }
  receive.feed(stream.subarray(0,1),accept);
  receive.feed(stream.subarray(1),accept);
  assert.deepEqual(packets,[[2,140],[3,0],[47,300]]);
  assert.throws(()=>receive.feed(Buffer.from([0]),accept));
});

test('position, command framing, velocity and signed block coordinates',()=>{
  const writes=[], events=[];
  const c=new Session('Lab_A',(...a)=>writes.push(a),e=>events.push(e));
  c.receive(51,Buffer.from([0,0,0,1]));
  const pos=xyz(1.5,65,-11.5);
  c.receive(74,join(vi(256),pos,Buffer.alloc(36)));
  assert.deepEqual(c.pos,[1.5,65,-11.5]);
  assert.deepEqual(writes.shift(),[0,vi(256),pos,Buffer.alloc(8)]);
  c.command('/obsidian queue classic');
  assert.deepEqual(writes.shift(),[7,str('obsidian queue classic')]);
  for(const line of ['duel Test classic','duel accept Test','accept','deny Test','obsidian accept Test']){
    c.command('/'+line);
    assert.deepEqual(writes.shift(),[7,str(line)]);
  }
  c.send(31,xyz(0,65,2));
  assert.deepEqual(c.pos,[0,65,2]);
  c.receive(104,Buffer.from([1,0]));
  assert.deepEqual(events.at(-1),{type:'velocity',velocity:[0,0,0]});
  c.receive(9,join(Buffer.alloc(8,255),vi(1536)));
  assert.deepEqual(events.at(-1),{type:'block',pos:[-1,-1,-1],state:1536});
});

test('only listed players appear in the peer map, movement and despawn update it',()=>{
  const c=new Session('Lab_A');
  for(const [id,listed] of [[2,1],[3,0]]) {
    const uuid=Buffer.alloc(16,id);
    c.receive(72,join(vi(13),vi(1),uuid,str('User'+id),vi(0),vi(0),vi(listed)));
    c.receive(1,join(vi(id),uuid,vi(161),xyz(10,65,0)));
  }
  c.receive(56,Buffer.from([2,1,240,0,0,0,8,0,0,0]));
  assert.equal(c.peers.size,1);
  const {motionAt,...peer}=c.peers.get(2);
  assert.ok(motionAt>0);
  assert.deepEqual(peer,{name:'User2',id:2,x:9,y:65,z:0.5,yaw:0,pitch:0,velocity:[-1,0,.5]});
  c.receive(79,Buffer.from([1,2]));
  assert.equal(c.peers.size,0);
});

test('inventory revisions, item components and Java modified UTF-8',()=>{
  const events=[];
  const c=new Session('Lab_A',null,e=>events.push(e));
  c.receive(19,join(vi(0),vi(9),vi(46),Buffer.alloc(36),vi(1),vi(1068),
    vi(1),vi(0),vi(37),Buffer.alloc(37),Buffer.alloc(10)));
  assert.equal(c.slots[36].item,1068);
  c.receive(21,join(vi(0),vi(10),Buffer.from([0,37,1]),vi(1430),
    Buffer.from([1,0,54,1,23,0,0,0])));
  assert.equal(c.slots[37].potion,23);
  assert.equal(c.state,10);
  c.receive(125,Buffer.from('080006eda0bdedb88000','hex'));
  assert.equal(events.at(-1).text,'😀');
  for(const [input,expected] of [
    ['§d§l◆ §8┃ §a§lDu hast gewonnen!','Du hast gewonnen!'],
    ['§d§l◆ §8┃ §f11 Treffer §8┃ §f28.0 Schaden §8┃ §f+0 Elo','11 Treffer | 28.0 Schaden | +0 Elo'],
    ['§b<Alex> §fDu hast gewonnen!','§b<Alex> §fDu hast gewonnen!']
  ]){
    const data=Buffer.from(input);
    c.receive(125,join(Buffer.from([8,0,data.length]),data,Buffer.from([0])));
    assert.equal(events.at(-1).text,expected);
  }
  assert.throws(()=>new Reader(Buffer.from([8,0,9])).component());
});

test('compound invitation reads only visible text, preserves both buttons and ignores click metadata',()=>{
  const utf=s=>join(Buffer.from([0,Buffer.byteLength(s)]),Buffer.from(s));
  const field=(k,v)=>join(vi(8),utf(k),utf(v));
  const button=(caption,verb)=>join(field('text','  ['+caption+']'),field('color','green'),
    vi(10),utf('click_event'),field('action','run_command'),field('command','/duel '+verb+' WrongName'),vi(0),vi(0));
  const data=join(vi(10),field('text','§d§l◆ §8┃ §fSteve fordert dich heraus (classic) · 30 s'),
    vi(9),utf('extra'),Buffer.from([10,0,0,0,2]),button('Annehmen','accept'),button('Ablehnen','deny'),vi(0),vi(0));
  const events=[],c=new Session('Lab_A',null,e=>events.push(e));
  const p={autoAccept:true,status:'Lobby'};
  c.receive(125,data);
  assert.equal(events[0].text,'Steve fordert dich heraus (classic) · 30 s  [Annehmen]  [Ablehnen]');
  assert.equal(update(p,events[0]),'accept Steve');
  c.receive(125,join(data.subarray(0,-1),vi(1)));
  assert.equal(update(p,events[1]),undefined);
  assert.throws(()=>c.receive(125,data.subarray(0,-1)));
  assert.throws(()=>new Reader(Buffer.from([9,10,127,255,255,255])).component());
  const stats='§d§l◆ §8┃ §f8 Treffer §8┃ §f20.0 Schaden §8┃ §a+16 Elo';
  c.receive(125,join(vi(8),utf(stats),vi(0)));
  update(p,events.at(-1));
  assert.equal(p.delta,16);
});

test('FIFO link keeps order while simulated latency drops',()=>{
  const received=[];
  const link=new Link(data=>received.push(data[0]),assert.fail);
  link.push(Buffer.from([1]),0);
  link.push(Buffer.from([2]),1000);
  link.push(Buffer.from([3]),0);
  assert.deepEqual(received,[1]);
  clearTimeout(link.timer);
  link.queue[0].at=0;
  link.drain();
  assert.deepEqual(received,[1,2,3]);
  link.push(Buffer.from([4]),1000);
  link.clear();
  assert.equal(link.bytes,0);
  assert.equal(link.timer,null);
});

test('network simulation applies jitter and ordered retransmission delays',async()=>{
 const {networkDelay}=await import('./client.mjs');
 assert.equal(networkDelay({ping:100}),50);
 assert.equal(networkDelay({ping:30,jitter:30},()=>0),0);
 assert.equal(networkDelay({ping:120,jitter:15,loss:10},()=>0),165);
 assert.equal(networkDelay({ping:120,jitter:15,loss:10},()=>.5),60);
});
