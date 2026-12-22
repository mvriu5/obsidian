// Packet fixtures only. No transport, game server, players or match runner.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {createFighter,randomFrom} from './fight.mjs';
import {skills,styles} from './rules.mjs';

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

test('Sumo keeps bare hands on Dohyo, then falls off the rim',()=>{
  const {tick,event,state,packets}=fixture();
  state.peers.get(2).y=71;
  event({type:'teleport',pos:[0.5,71,0.5]});
  tick('fight','Red','sumo');
  assert.deepEqual(packets.map(p=>p.id),[31,46,1]);
  assert.equal(packets[0].data.readDoubleBE(8),71);
  event({type:'teleport',pos:[8.15,71,.5]});
  event({type:'velocity',velocity:[.3,0,0]});
  tick('passive','','sumo');
  tick('passive','','sumo');
  assert.ok(packets.at(-1).data.readDoubleBE(8)<70.95);
});

test('Soup consumes stew then exchanges the bowl for a reserve stew',()=>{
  const {tick,state,packets}=fixture();
  state.slots[37]={item:1084,count:1};
  state.slots[11]={item:1084,count:1};
  state.hp=12;
  tick('fight','Red','soup');
  assert.equal(packets.at(-1).id,67);
  state.hp=19;
  state.slots[37]={item:1029,count:1};
  tick('fight','Red','soup');
  assert.deepEqual([...packets.find(p=>p.id===18).data],[0,6,0,11,1,2,0,0]);
});

test('Boxing selects its sword while Gapple eats before resuming melee',()=>{
  for(const kit of ['boxing','gapple']){
    const {tick,state,packets}=fixture();
    state.hp=11;state.slots[36]={item:1073,count:1};
    if(kit==='gapple')state.slots[37]={item:1123,count:64};
    tick('fight','Red',kit);
    assert.equal(packets.at(-1).id,kit==='boxing'?1:67);
    if(kit==='gapple'){
      for(let i=0;i<35;i++)tick('fight','Red',kit);
      assert.equal(packets.at(-1).id,1);
    }
  }
});

test('Archer uses the bow for a full draw before releasing',()=>{
  const {tick,state,packets}=fixture();
  state.slots[36]={item:1031,count:1};
  state.slots[9]={item:1032,count:64};
  for(let i=0;i<21;i++)tick('fight','Red','archer');
  assert.equal(packets.filter(p=>p.id===67).length,1);
  assert.ok(!packets.some(p=>p.id===41||p.id===1));
  tick('fight','Red','archer');
  assert.equal(packets.at(-1).id,41);
  assert.equal(packets.at(-1).data[0],6);
});

test('BedFight mines only the opposing marker with signed coordinates',()=>{
  for(const sign of [-1,1]){
    const {tick,event,state,packets}=fixture();
    state.pos=[.5-10*sign,65,.5];
    event({type:'teleport',pos:state.pos});
    tick('fight','Red','bedfight');
    event({type:'teleport',pos:[.5+14*sign,65,.5]});
    tick('fight','Red','bedfight');
    const packet=packets.at(-1);
    assert.equal(packet.id,41);
    assert.equal(packet.data.readBigInt64BE(1),(BigInt(sign*16)<<38n)|65n);
    event({type:'block',pos:[sign*16,65,0],state:0});
    for(let i=0;i<15;i++)tick('fight','Red','bedfight');
    assert.equal(packets.filter(p=>p.id===41).length,1);
  }
});

test('Bridge runs across the opposing capture pad',()=>{
  const {tick,event,packets}=fixture();
  event({type:'teleport',pos:[-9.5,65,.5]});
  for(let i=0;i<120;i++)tick('fight','Red','bridge');
  const last=packets.filter(p=>p.id===31).at(-1).data;
  assert.ok(Math.abs(last.readDoubleBE(0)-16.5)<1.5);
  assert.ok(Math.abs(last.readDoubleBE(16)-.5)<1.5);
});

test('FireballFight and PearlFight use their ranged items',()=>{
  for(const [kit,item] of [['fireballfight',1394],['pearlfight',1289]]){
    const {tick,state,packets}=fixture();
    state.peers.get(2).x=19;
    state.slots[37]={item,count:4};
    for(let i=0;i<12;i++)tick('fight','Red',kit);
    assert.equal(packets.filter(p=>p.id===67).length,1);
  }
});

test('skill levels cover every rule entry and change reaction, range and rate',()=>{
  const run=skill=>{
    const packets=[];
    const state={pos:[0,65,0],hp:20,state:6,slots:Array.from({length:46},()=>({item:0,count:0})),
      peers:new Map([[2,{id:2,name:'Red',x:2.2,y:65,z:0}]]),send(id,...f){packets.push({id,data:Buffer.concat(f)});}};
    const {tick}=createFighter(state,{skill,random:randomFrom(7)});
    for(let i=0;i<60;i++)tick('fight','Red');
    const yaws=packets.filter(p=>p.id===31).map(p=>p.data.readFloatBE(24));
    return {hits:packets.filter(p=>p.id===1).length,spread:Math.max(...yaws)-Math.min(...yaws)};
  };
  const [beginner,average,expert]=skills.map(run);
  assert.ok(beginner.hits<average.hits && average.hits<expert.hits);
  assert.ok(beginner.spread>average.spread && average.spread>expert.spread);
  assert.deepEqual(run('average'),average);
});

test('styles strafe, release W and blockhit with matching use and release',()=>{
  const run=(style,hp=20)=>{
    const {state,packets}=fixture();
    state.hp=hp;
    state.peers.get(2).x=3.4;
    const {tick}=createFighter(state,{skill:'expert',style,random:randomFrom(3)});
    for(let i=0;i<120;i++)tick('fight','Red');
    return packets;
  };
  const keys=rows=>rows.filter(p=>p.id===43).map(p=>p.data[0]);
  assert.ok(keys(run('strafe')).some(k=>k&12));
  assert.ok(!keys(run('rush')).some(k=>k&14));
  assert.ok(keys(run('defensive',5)).includes(2));
  const guard=run('defensive');
  const used=guard.filter(p=>p.id===67).length, released=guard.filter(p=>p.id===41).length;
  assert.ok(used>0 && used-released<=1);
  // Every use must be followed by its release before the next attack.
  let open=false;
  for(const p of guard){
    if(p.id===67)open=true;
    if(p.id===41)open=false;
    if(p.id===1)assert.equal(open,false);
  }
  assert.ok(styles.length===4);
});

test('a click with the crosshair off the target only swings',()=>{
  const {state,packets}=fixture();
  // Beginners click every 6 ticks and see the target 4 ticks late.
  const fighter=createFighter(state,{skill:'beginner',random:()=>.5});
  const click=()=>packets.splice(0).filter(p=>p.id===46||p.id===1).map(p=>p.id);
  fighter.tick('fight','red');
  assert.deepEqual(click(),[46,1]);
  fighter.tick('fight','red');
  fighter.tick('fight','red');
  Object.assign(state.peers.get(2),{x:-2});
  for(let i=0;i<4;i++)fighter.tick('fight','red');
  assert.deepEqual(click(),[46]);
  for(let i=0;i<6;i++)fighter.tick('fight','red');
  assert.deepEqual(click(),[46,1]);
});
