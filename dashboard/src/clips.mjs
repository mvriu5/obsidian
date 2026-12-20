export const maxBytes=24*1024*1024, format='obsidian-lab-1'
const profiles=[['tps'],['mspt'],['memoryMiB']]
function check(ok){if(!ok)throw Error('Ungültige Replay-Datei.');}
const numeric=n=>Number.isFinite(n)&&Math.abs(n)<1e14;
function vector(v,n){check(Array.isArray(v)&&v.length===n&&v.every(numeric));}
export function validate(file){
  check(file?.format===format&&Array.isArray(file.frames)&&file.frames.length>0&&file.frames.length<=2400);
  let at=0;
  for(const f of file.frames){
    check(numeric(f.at)&&f.at>at);
    at=f.at;
    const d=f.data;
    check(Array.isArray(d.players)&&Array.isArray(d.guests)&&d.players.length+d.guests.length<=512&&numeric(d.connected));
    for(const row of [...d.players,...d.guests]){
      check(typeof row.name==='string'&&/^[a-zA-Z0-9_]{1,16}$/.test(row.name));
      for(const [key,value] of Object.entries(row)){
        if(value==null)continue;
        if(key==='blocks'){
          check(Array.isArray(value)&&value.length<=2048);
          for(const b of value)vector(b,4);
        }else if(['pos','impulse','velocity','hitbox'].includes(key))vector(value,key==='hitbox'?2:3);
        else if(['reach','hp','yaw','pitch','eyeHeight','started','team','actionAt','attacks','ping'].includes(key))check(numeric(value));
        else check(typeof value==='string'||typeof value==='boolean'||numeric(value));
      }
      for(const field of ['map','kit','status','activity'])check(row[field]==null||typeof row[field]==='string');
      check(row.arena==null||typeof row.arena==='string');
    }
    check(d.reports==null);
    check(d.metrics&&typeof d.metrics==='object'&&!Array.isArray(d.metrics)&&profiles.every(([key])=>d.metrics[key]==null||numeric(d.metrics[key])));
    check(Array.isArray(d.events)&&d.events.length<=10&&d.events.every(e=>typeof e.text==='string'&&typeof e.time==='string'));
    if(d.run)check(['count','limit','rounds','wins','losses','errors'].every(k=>numeric(d.run[k]))&&typeof d.run.detail==='string');
  }
  return file.frames;
}
export function save(data,name){
  const a=document.createElement('a');
  a.href=URL.createObjectURL(new Blob([JSON.stringify(data)],{type:'application/json'}));
  a.download='obsidian-'+name+'-'+Date.now()+'.json';
  a.click();setTimeout(()=>URL.revokeObjectURL(a.href),30000);
}

export const isReplayId=id=>typeof id==='string'&&/^[a-f0-9]{16}$/.test(id)
const tick=n=>Number.isSafeInteger(n)&&n>=0&&n<=1e9
// Server captures use match ticks and a stable roster. Expand only the selected replay.
export function serverClip(file){
  check(isReplayId(file?.id)&&typeof file.map==='string'&&typeof file.kit==='string')
  check(Array.isArray(file.players)&&file.players.length>0&&file.players.length<=64)
  check(file.players.every(name=>typeof name==='string'&&/^[a-zA-Z0-9_]{1,16}$/.test(name)))
  check(file.winner==null||typeof file.winner==='string')
  check(Array.isArray(file.frames)&&file.frames.length>0&&file.frames.length<=100000)
  check(Array.isArray(file.highlights)&&file.highlights.length<=10000)
  for(const event of file.highlights){
    check(tick(event.tick)&&['hit','kill','combo'].includes(event.kind))
    check(typeof event.player==='string'&&typeof event.target==='string')
  }
  let prev=-1,rows=0
  return file.frames.map(f=>{
    check(tick(f.tick)&&f.tick>prev&&Array.isArray(f.players)&&f.players.length===file.players.length)
    prev=f.tick
    const players=[]
    f.players.forEach((v,i)=>{
      if(v===null)return
      check(++rows<=400000&&Array.isArray(v)&&v.length===8)
      check(v.every((n,k)=>k===6?typeof n==='boolean':numeric(n)))
      const [x,y,z,yaw,pitch,hp,sneak,hits]=v
      players.push({name:file.players[i],arena:file.id,map:file.map,kit:file.kit,
        pos:[x,y,z],yaw,pitch,hp,sneak,hits,status:'Kampf',eyeHeight:sneak?1.27:1.62})
    })
    return {at:1+f.tick*50,tick:f.tick,data:{players,guests:[],events:[],metrics:{},connected:players.length}}
  })
}

export function frameAt(frames,tick){
  let lo=0,hi=frames.length-1
  while(lo<hi){
    const mid=Math.floor((lo+hi)/2)
    if(frames[mid].tick<tick)lo=mid+1
    else hi=mid
  }
  return lo
}

export function capture(clip,state,now=Date.now()){
 const {connected,players,guests,run,metrics,events}=state
 const frame={at:Math.max(now,(clip.frames.at(-1)?.at||0)+1),data:{connected,players,guests,run,metrics,events:events.slice(-10)}}
 const size=new Blob([JSON.stringify(frame)]).size+1
 if(clip.frames.length>=2400||clip.bytes+size>maxBytes-1024)return false
 clip.frames.push(frame)
 clip.bytes+=size
 return true
}
