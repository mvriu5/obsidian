import test from 'node:test'
import assert from 'node:assert/strict'
import {frameAt,isReplayId,serverClip,replayScene} from '../../dashboard/src/clips.mjs'

function replay(){
 return {
  id:'0000ab12cd34ef56',players:['Nova','Rook'],map:'Sakura',kit:'classic',
  highlights:[{tick:3,kind:'combo',player:'Nova',target:'Rook'}],
  frames:[
   {tick:0,players:[[0,65,0,90,-6,20,false,0],[4,65,0,-90,0,18,true,1]]},
   {tick:4,players:[null,[2,65,0,-90,1,16,true,2]]}
  ]
 }
}

test('archive preserves tick timing, POV angles and roster indices across gaps',()=>{
 const file=replay(),frames=serverClip(file)
 assert.equal(frames[1].at-frames[0].at,200)
 assert.equal(frames[0].data.players[0].pitch,-6)
 assert.equal(frames[1].data.players[0].name,'Rook')
 assert.equal(frames[1].data.players[0].eyeHeight,1.27)
 assert.equal(frameAt(frames,file.highlights[0].tick),1)
 assert.equal(frameAt(frames,0),0)
 assert.equal(frameAt(frames,5),1)
})

test('archive rejects invalid links and malformed data before rendering',()=>{
 for(const value of ['../test','',42,'z'.repeat(16)])assert.equal(isReplayId(value),false)
 for(const change of [f=>f.frames[0].players[0][3]=null,f=>f.frames[1].tick=0,
  f=>f.highlights[0].kind='unknown',f=>f.players.pop(),f=>f.map={}]){
  const file=replay()
  change(file)
  assert.throws(()=>serverClip(file))
 }
})

test('native checkpoints restore world, projectiles, effects, and equipment after scrubbing',()=>{
 const file=replay()
 const e=(tick,kind,...data)=>({tick,kind,data})
 const block=e(1,'block',2,65,4,89,'minecraft:water')
 const arrow=e(2,'shot',75,'arrow',3,66,2,0,-10,0,[[1,[12,15]]])
 const equip=e(1,'gear',0,'bow','air',12,0,{slots:[{slot:36,stack:{item:'bow',count:1}}]})
 const flag=e(1,'metadata',0,[0,0,1,255])
 const effect=e(1,'effect',0,2,1,101)
 file.version=2
 file.events=[block,equip,flag,effect,arrow,e(100,'sound','arrow_hit',4,65,2,[0]),e(100,'impact',35,[1,2,3,4,5]),
  e(100,'particle',1,67,2,14,[12]),e(101,'swing',0,3,[4]),e(101,'remove',75),e(102,'reset')]
 file.keyframes=[{tick:100,state:[block,equip,flag,effect,arrow]}]
 serverClip(file)
 const timeline=replayScene(file)
 const direct=timeline.seek(100)
 assert.equal(direct.tiles[0][3],89)
 assert.equal(direct.shots[0][1],'arrow')
 assert.equal(direct.poses[0].gear[1],'bow')
 assert.equal(direct.poses[0].burning,true)
 assert.equal(direct.particles.length,1)
 assert.equal(direct.poses[0].effects.length,1)
 assert.equal(timeline.sounds(99,101).length,1)
 assert.equal(timeline.seek(101).poses[0].actionAt,5051)
 const end=timeline.seek(102)
 assert.equal(end.tiles.length+end.shots.length+end.poses[0].effects.length,0)
 assert.deepEqual(timeline.seek(100),direct)
 assert.equal(timeline.seek(0).tiles.length,0)
 assert.deepEqual(timeline.seek(100),direct)
 assert.equal(timeline.seek(101).shots.length,0)
 file.events[0].data[0]=NaN
 assert.throws(()=>serverClip(file))
})
