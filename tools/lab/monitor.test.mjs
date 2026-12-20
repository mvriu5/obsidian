import test from 'node:test';
import assert from 'node:assert/strict';
import {snapshot,observeAction,blockChange} from './monitor.mjs';
import {handler} from './main.mjs';
import {readFile} from 'node:fs/promises';

function record(id, ...seen) {
  const peers=new Map(seen.map(n=>[n,{id:n,name:'P'+n,x:5,y:65,z:3}]));
  return {name:'P'+id,status:'Kampf',kit:'classic',map:'Oasis',mode:'fight',
    client:{id,peers,hp:12,pos:[1,65,3],slots:[]}};
}

test('two matches on the same map have distinct trackers, with a guest only once',()=>{
  const a=record(1,2),b=record(2,1),c=record(3,4);
  const {players,guests}=snapshot([a,b,c]);
  assert.equal(players[0].arena,players[1].arena);
  assert.notEqual(players[0].arena,players[2].arena);
  assert.equal(guests.length,1);
  assert.equal(guests[0].arena,players[2].arena);
  assert.equal(guests[0].hp,null);
  assert.deepEqual(guests[0].pos,[5,65,3]);
  c.status='Lobby';
  const lobby=snapshot([c]);
  assert.equal(lobby.players[0].arena,null);
  assert.equal(lobby.guests[0].map,'Astral Court');
});
test('party keeps identity through elimination and missing peer',()=>{
  const team=[record(1,2,3,4),record(2,1,3,4),record(3,1,2,4),record(4,1,2,3)];
  const first=snapshot(team).players[0].arena;
  team[0].status='Zuschauer';
  team.slice(1).forEach(p=>p.client.peers.delete(1));
  assert.ok(snapshot(team).players.every(p=>p.arena===first));
});
test('item use, attack attempts and expiry are separate from hp',()=>{
  const a=record(1);
  a.client.slots[37]={item:1289};
  observeAction(a,54,[Buffer.from([0,1])],0);
  observeAction(a,67,[],0);
  assert.equal(snapshot([a],300).players[0].activity,'Enderperle');
  observeAction(a,1,[],500);
  const shot=snapshot([a],700).players[0];
  assert.equal(shot.activity,'Angriff');
  assert.equal(shot.attacks,1);
  assert.equal(shot.hp,12);
  assert.notEqual(snapshot([a],2000).players[0].activity,'Angriff');
});
test('all calibrated map images available from strict static routes',async()=>{
  const file=await readFile(new URL('./public/atlas.js',import.meta.url),'utf8');
  const models=JSON.parse(file.match(/\[[\s\S]*\]/)[0]);
  assert.equal(models.length,11);
  assert.equal(models[7].name,'Dohyo');
  const geometry=await readFile(new URL('./public/geometry.js',import.meta.url),'utf8');
  const {arenas}=JSON.parse(geometry.match(/\{.*\}/)[0]);
  assert.equal(arenas.length,models.length-1);
  const ring=Buffer.from(arenas[6],'base64');
  // Coordinates use an offset of 128. The ring surface is one block below the feet.
  assert.ok(ring.some((x,i)=>i%4===0 && x===128 && ring[i+1]===127 && ring[i+2]===128));
  for(const m of models)for(const p of [m.top,m.iso]){
    const handle=handler({});
    let buffer;
    await handle({headers:{host:'127.0.0.1:8765'},method:'GET',url:'/'+p.file},{
      writeHead:(s,h)=>{assert.equal(s,200);assert.equal(h['Content-Type'],'image/png');},
      end:data=>{buffer=data;}
    });
    assert.equal(buffer.readUInt32BE(16),p.w);
    assert.equal(buffer.readUInt32BE(20),p.h);
    assert.ok(-p.L*p.scale<p.w && -p.T*p.scale<p.h);
  }
});

test('camera receives orientation and bounded BuildUHC edits once per arena',()=>{
  const a=record(1,2),b=record(2,1);
  a.kit=b.kit='builduhc';
  const facing=Buffer.alloc(8);facing.writeFloatBE(-90);
  observeAction(a,31,[Buffer.alloc(24),facing]);
  for(const p of [a,b]){
    blockChange(p,{type:'block',pos:[4,65,2],state:14});
    blockChange(p,{type:'block',pos:[3,65,2],state:15});
    blockChange(p,{type:'block',pos:[3,65,2],state:0});
    blockChange(p,{type:'block',pos:[4,64,2],state:89});
  }
  const {players}=snapshot([a,b]);
  assert.equal(players[0].yaw,-90);
  assert.deepEqual(players[0].blocks,[[4,0,2,14]]);
  assert.equal(players[1].blocks,undefined);
});

test('attack estimates use eye height and target bounds; old velocity decays',()=>{
  const p=record(1,2);
  p.client.peers.get(2).sneak=true;
  const xyz=Buffer.alloc(24);
  [1.25,65,3].forEach((v,i)=>xyz.writeDoubleBE(v,8*i));
  observeAction(p,31,[xyz,Buffer.alloc(8)],1234);
  observeAction(p,1,[Buffer.from([2])],1234);
  const a=snapshot([p],1250);
  assert.deepEqual(a.players[0].velocity,[.25,0,0]);
  assert.deepEqual(a.guests[0].hitbox,[.6,1.5]);
  assert.equal(a.players[0].reach,3.702);
  assert.equal(a.players[0].attackTarget,'P2');
  assert.deepEqual(snapshot([p],1500).players[0].velocity,[0,0,0]);
});

test('victory stays in the camera until return',()=>{
  const p=record(1,2);
  const old=snapshot([p]).players[0].arena;
  Object.assign(p,{status:'Rundenende',result:'win'});
  const row=snapshot([p]).players[0];
  assert.equal(row.map,'Oasis');
  assert.equal(row.arena,old);
  assert.equal(row.activity,'Sieg');
  p.status='Lobby';
  assert.equal(snapshot([p]).players[0].arena,null);
});
