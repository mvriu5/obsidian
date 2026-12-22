// Live view of one match. The server repeats changed blocks only after a new
// revision, so the previous list is kept until then.
export function nextScene(last,reply,startTick){
 if(!reply?.ready||reply.start!==startTick)return null
 return {live:true,rev:reply.rev,tick:reply.tick,players:reply.players,shots:reply.shots,
  tiles:reply.tiles??last?.tiles??[],particles:[]}
}
// Combine fresh bodies with the slower dashboard roster.
export function liveRows(scene,rows){
 if(!scene)return rows
 return rows.map(({blocks,...row})=>{
  const p=scene.players.find(p=>p.id===row.id)
  if(!p)return row
  const slots=p.armor.flatMap((item,i)=>item?[{slot:5+i,stack:{item}}]:[])
  return {...row,source:p.source,pos:p.pos,yaw:p.yaw,pitch:p.pitch,hp:p.hp,sneak:p.sneak,
   gear:[p.source,p.held,p.off,0,0,{slots}],flags:[p.source,p.sprint,p.using,p.blocking]}
 })
}
