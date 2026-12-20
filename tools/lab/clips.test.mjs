import test from 'node:test'
import assert from 'node:assert/strict'
import {capture,validate,maxBytes,format} from '../../dashboard/src/clips.mjs'
import {Lab} from './lab.mjs'

const frame=()=>({at:1,data:{connected:1,players:[{name:'Nova',arena:'A1',pos:[1,65,0],map:'Sakura',kit:'classic',hp:17}],guests:[],events:[],metrics:{tps:20}}})
test('legacy clips load and recorded data survives JSON round trip',()=>{
 const old=frame()
 assert.deepEqual(validate({format:'obsidian-lab-1',frames:[old]}),[old])
 const lab=new Lab({ready:true,metrics:{tps:20,mspt:null}})
 for(let i=0;i<20;i++)lab.log(String(i))
 const clip={frames:[],bytes:0}
 for(let i=0;i<2;i++)assert.equal(capture(clip,lab.state(),10),true)
 const frames=validate(JSON.parse(JSON.stringify({format,frames:clip.frames})))
 assert.deepEqual(frames.map(f=>f.at),[10,11])
 assert.equal(frames[0].data.events.length,10)
 assert.equal(frames[0].data.reports,undefined)
})
test('recording limits do not truncate existing frames',()=>{
 for(const clip of [{frames:[],bytes:maxBytes},{frames:Array(2400).fill(frame()),bytes:0}]){
  const n=clip.frames.length
  assert.equal(capture(clip,frame().data),false)
  assert.equal(clip.frames.length,n)
 }
})
test('reject invalid timestamps, geometry, player fields and nested reports',()=>{
 for(const change of [f=>f.at=-1,f=>f.data.players[0].pos=[0,5],f=>f.data.players[0].kit=3,
  f=>f.data.players[0].blocks=[[0,0,Infinity,14]],f=>f.data.reports={},f=>f.data.events=[{}]]){
  const f=frame()
  change(f)
  assert.throws(()=>validate({format,frames:[f]}))
 }
 assert.throws(()=>validate({format,frames:[frame(),frame()]}))
})
