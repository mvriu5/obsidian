import { Reader } from './codec.mjs';

const eyeHeight=sneak=>sneak?1.27:1.62;
const height=sneak=>sneak?1.5:1.8;
const telemetry=(p,now)=>({
  hitbox:[.6,height(p.sneak)],eyeHeight:eyeHeight(p.sneak),
  velocity:p.velocity && now-p.motionAt<200 ? p.velocity.map(v=>Math.round(v*1000)/1000):[0,0,0],
  pitch:p.pitch??0,impulse:p.impulse,impulseAt:p.impulseAt,ping:p.ping,jitter:p.jitter,loss:p.loss,
  reach:p.reach,attackAt:p.attackAt,attackTarget:p.attackTarget
});

// Local eye-to-box distance at attack time. This does not claim that a server hit landed.
function attack(p,target,now){
  p.attackAt=now;
  p.attackTarget=target?.name??null;
  p.reach=null;
  if(!target) return;
  const [x,y,z]=p.client.pos;
  const dy=y+eyeHeight(p.sneak)-target.y;
  const d=Math.hypot(Math.max(0,Math.abs(x-target.x)-.3),
    Math.max(0,-dy,dy-height(target.sneak)),Math.max(0,Math.abs(z-target.z)-.3));
  p.reach=Math.round(d*1000)/1000;
}

// Snapshots use only local clients' observations. No additional queries to the game.
export function observeAction(p,kind,fields,now=Date.now()) {
  if(kind===31 && fields[1]?.length>=8) {
    p.yaw=fields[1].readFloatBE();
    p.pitch=fields[1].readFloatBE(4);
  }
  if((kind===30||kind===31)&&fields[0]?.length>=24){
    const xyz=new Reader(fields[0]).xyz();
    const ticks=Math.max(1,(now-(p.motionAt??now))/50);
    p.velocity=xyz.map((v,i)=>(v-p.client.pos[i])/ticks);
    p.motionAt=now;
  }
  if(kind===43) p.sneak=!!(fields[0]?.[0]&32);
  if(kind===1) attack(p,fields[0]&&p.client.peers.get(new Reader(fields[0]).int()),now);
  if (kind===54) p.slot=fields[0]?.[1];
  const held=p.client?.slots[36+(p.slot||0)];
  const action=kind===1?'Angriff':kind===66?'Baut':kind===67?
    (held?.potion?'Trank':held?.item===1084?'Suppe':held?.item===1123?'Goldapfel':held?.item===1289?'Enderperle':'Item'):null;
  if(action) {p.action=action;p.actionAt=now;p.until=now+(kind===1?650:1500);}
  if(kind===1) p.attacks=(p.attacks||0)+1;
}
export function blockChange(p,e){
  if(e.type!=='block'||p.status!=='Kampf'||!['builduhc','bridge','bedfight','fireballfight'].includes(p.kit)) return;
  const [x,y,z]=e.pos;
  if(y<65||y>=70||Math.abs(x)>32||Math.abs(z)>32)return;
  p.edits??=new Map();
  const key=e.pos.join(',');
  if(e.state===0)p.edits.delete(key);
  else if((e.state===14||e.state===15||(e.state>=89&&e.state<=120)) && (p.edits.has(key)||p.edits.size<512))
    p.edits.set(key,[x,y-65,z,e.state]);
}
const active=p=>['Kampf','Countdown','Rundenende'].includes(p.status);
const coords=pos=>pos?.map(n=>Math.round(n*100)/100);
export function snapshot(players,now=Date.now()){
  const all=[...players], byId=new Map(all.filter(p=>p.client).map(p=>[p.client.id,p]));
  const external=new Map();
  for(const p of all) {
    if(!p.client) continue;
    if(!active(p)) {
      if(['Lobby','Warteschlange'].includes(p.status)){
        for(const q of p.client.peers.values()) if(!byId.has(q.id) && !external.has(q.id)){
          external.set(q.id,{...telemetry(q,now),name:q.name,external:true,activity:'Java-Client',status:'Lobby',
            map:'Astral Court',pos:coords([q.x,q.y,q.z]),hp:null});
        }
      }
      continue;
    }
    // Keep an arena's ID stable after a party member leaves or is eliminated.
    const peers=[...p.client.peers.values()];
    const group=peers.map(q=>byId.get(q.id)).filter(q=>q && active(q) && q.map===p.map);
    p.arena=p.arena || group.find(q=>q.arena)?.arena || 'A'+Math.min(p.client.id,...peers.map(q=>q.id));
    for(const q of group) q.arena=p.arena;
    for(const q of peers) if(!byId.has(q.id)) external.set(q.id,{
      ...telemetry(q,now),name:q.name,status:p.status,arena:p.arena,map:p.map,kit:p.kit,external:true,yaw:q.yaw,actionAt:q.actionAt,
      pos:coords([q.x,q.y,q.z]),hp:null,activity:'Java-Client',started:p.started
    });
  }
  const included=new Set();
  const rows=all.map(p=>{
    const c=p.client, battle=active(p);
    if(!battle && p.status!=='Zuschauer') p.arena=null;
    const pos=coords(c?.pos);
    let activity=p.status;
    if(p.status==='Kampf') {
      activity=p.until>now?p.action:p.mode==='passive'?'Passiv':p.mode==='approach'?'Annäherung':'Verfolgt Gegner';
    } else if(p.status==='Rundenende') activity=p.result==='win'?'Sieg':'Niederlage';
    else if(p.status==='Lobby' && p.result) activity='Lobby · '+({win:'Sieg',loss:'Niederlage',draw:'Remis'})[p.result];
    let blocks;
    if(battle&&p.edits?.size&&!included.has(p.arena)){
      blocks=Array.from(p.edits.values());
      included.add(p.arena);
    }
    return {...telemetry(p,now),blocks,name:p.name,kit:p.kit,mode:p.mode,status:p.status,hp:c?.hp??20,
      autoAccept:p.autoAccept,target:p.target,activity,pos,team:p.team||0,opponent:p.opponent,
      map:battle||p.arena?p.map:'Astral Court',arena:p.arena,started:p.started,
      attacks:p.attacks||0,yaw:p.yaw,actionAt:p.actionAt,result:p.result,delta:p.delta};
  });
  return {players:rows,guests:[...external.values()]};
}
