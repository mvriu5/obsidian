import test from 'node:test'
import assert from 'node:assert/strict'
import {liveRows,nextScene} from '../../dashboard/src/scene.mjs'

const reply={ready:true,start:40,rev:7,tick:90,shots:[],players:[
 {id:2,source:0,pos:[1,2,3],yaw:5,pitch:6,hp:7,sneak:true,sprint:true,using:false,blocking:true,held:'iron_sword',off:'air',armor:[null,'iron_chestplate',null,null]}]}

test('blocks survive replies without a new revision but not a new match',()=>{
 const first=nextScene(null,{...reply,tiles:[[0,65,0,1,'stone']]},40)
 const second=nextScene(first,reply,40)
 assert.equal(second.tiles,first.tiles)
 assert.equal(nextScene(second,reply,41),null)
 assert.equal(nextScene(second,{ready:false},40),null)
 assert.deepEqual(nextScene(null,reply,40).tiles,[])
})

test('fresh bodies replace the slower roster and keep unknown players',()=>{
 const rows=[{id:2,name:'A',pos:[0,0,0],blocks:[[1,2,3,4]]},{id:9,name:'B',pos:[4,4,4]}]
 assert.equal(liveRows(null,rows),rows)
 const [a,b]=liveRows(nextScene(null,reply,40),rows)
 assert.deepEqual(a.pos,[1,2,3])
 assert.equal(a.name,'A')
 assert.equal(a.blocks,undefined)
 assert.deepEqual(a.gear[5].slots,[{slot:6,stack:{item:'iron_chestplate'}}])
 assert.equal(a.flags[3],true)
 assert.deepEqual(b.pos,[4,4,4])
})
