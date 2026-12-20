import test from 'node:test'
import assert from 'node:assert/strict'
import {frameAt,isReplayId,serverClip} from '../../dashboard/src/clips.mjs'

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
