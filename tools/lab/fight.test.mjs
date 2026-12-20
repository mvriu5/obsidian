// Packet fixtures only. No transport, game server, players or match runner.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {createFighter} from './fight.mjs';

function fixture() {
  const packets = [];
  const state = {
    pos:[0,65,0], hp:20, state:6,
    peers:new Map([[2,{id:2,name:'Red',x:2,y:65,z:0}],
      [3,{id:3,name:'Blue',x:0,y:65,z:1}]]),
    slots:Array.from({length:46},()=>({item:0,count:0})),
    send(id,...fields) { packets.push({id,data:Buffer.concat(fields)}); }
  };
  state.slots[36] = {item:1068,count:1};
  return {state, packets, ...createFighter(state)};
}

test('passive, approach and named target emit distinct packets',()=>{
  const {tick,packets} = fixture();
  tick('passive');
  tick('fight','absent');
  assert.equal(packets.length,0);
  tick('approach');
  assert.deepEqual(packets.map(p=>p.id),[31]);
  tick('fight','red');
  assert.equal(packets.at(-1).id,1);
  assert.equal(packets.at(-1).data[0],2);
  assert.equal(packets[1].data.readFloatBE(24),-90);
});

test('impulse, gravity and server correction replace predicted position',()=>{
  const {tick,event,packets} = fixture();
  event({type:'velocity',velocity:[-0.4,0.4,0]});
  tick('passive');
  assert.equal(packets[0].data.readDoubleBE(0),-0.4);
  assert.equal(packets[0].data.readDoubleBE(8),65.4);
  assert.equal(packets[0].data[32],0);
  event({type:'teleport',pos:[1,65,0]});
  tick('approach','Red');
  assert.equal(packets.at(-1).data.readDoubleBE(0),1);
  assert.equal(packets.at(-1).data[32],1);
});

test('potion aims down, apple keeps the selected hand, reserve uses current revision',()=>{
  for (const stack of [{item:1467,potion:25},{item:1123}]) {
    const {state,tick,packets}=fixture();
    state.hp=9;
    state.slots[39]={...stack,count:1};
    tick('fight');
    assert.deepEqual(packets.map(p=>p.id),[31,54,67]);
    assert.equal(packets[1].data.readInt16BE(),3);
    assert.equal(packets[2].data.readFloatBE(6),stack.potion?90:0);
    if (!stack.potion) {
      for (let i=0;i<32;i++) tick('fight');
      assert.equal(packets.filter(p=>p.id===54).length,1);
      assert.ok(!packets.some(p=>p.id===1));
    }
  }
  const {state,tick,packets}=fixture();
  state.slots[10]={item:1467,potion:25,count:1};
  tick('fight');
  assert.deepEqual([...packets.find(p=>p.id===18).data],[0,6,0,10,1,2,0,0]);
});

test('distant target triggers movement, then a pearl with a cooldown',()=>{
  const {state,tick,packets}=fixture();
  state.slots[37]={item:1289,count:16};
  state.peers.get(2).x=20;
  for(let i=0;i<15;i++) tick('fight','Red');
  assert.ok(packets.find(p=>p.id===31).data.readDoubleBE(0)>0);
  assert.equal(packets.filter(p=>p.id===67).length,1);
});
