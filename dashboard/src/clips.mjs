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

export const archiveBytes=64*1024*1024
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
  validateEvents(file)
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
      players.push({source:i,name:file.players[i],arena:file.id,map:file.map,kit:file.kit,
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

// Native replays use world coordinates. Validate imported JSON before the
// renderer or Web Audio sees it. Keep old movement-only files readable.
function validateEvents(file){
 if((file.version??0)<2&&!file.events?.length&&!file.keyframes?.length)return
 check(file.version===2&&Array.isArray(file.events)&&file.events.length<=1200000)
 check(Array.isArray(file.keyframes)&&file.keyframes.length<=3000)
 let n=0
 function verify(list,ordered){
  let last=-1
  for(const event of list){
   check(++n<=1600000&&tick(event?.tick)&&(!ordered||event.tick>=last))
   last=event.tick
   const {kind,data:d}=event
   check(typeof kind==='string'&&Array.isArray(d)&&d.length<=48)
   const used={impact:1,metadata:1,shot:8,particle:4,gear:5,sound:4,swing:2,hurt:2,knockback:4}[kind]??d.length
   check(d.slice(0,used).every(v=>v==null||numeric(v)||typeof v==='boolean'||typeof v==='string'&&v.length<=256))
   if(kind==='gear'&&d[5]!=null){
    check(Array.isArray(d[5].slots)&&d[5].slots.length<=60)
    for(const entry of d[5].slots)check(Number.isInteger(entry?.slot)&&typeof entry.stack?.item==='string'&&numeric(entry.stack.count))
   }
   const position=start=>[0,1,2].every(k=>numeric(d[start+k])&&Math.abs(d[start+k])<1e6)
   if(kind==='block')check(position(0)&&d.slice(0,4).every(Number.isInteger)&&Number.isInteger(d[3]))
   if(kind==='shot')check(Number.isInteger(d[0])&&position(2))
   if(kind==='sound')check(position(1))
   if(kind==='particle')check(position(0))
   if(['gear','swing','hurt','flags','effect','knockback'].includes(kind))check(Number.isInteger(d[0])&&d[0]>=0&&d[0]<file.players.length)
  }
 }
 verify(file.events,true)
 let previous=-1
 for(const key of file.keyframes){
  check(tick(key?.tick)&&key.tick>previous&&Array.isArray(key.state))
  previous=key.tick
  verify(key.state,false)
 }
}
function after(list,t){
 let lo=0,hi=list.length
 while(lo<hi){
  const mid=(lo+hi)>>1
  if(list[mid].tick<=t)lo=mid+1
  else hi=mid
 }
 return lo
}

// A mutable cursor advances once per playback step. Returned snapshots never
// alias mutable maps. Seeking rebuilds from the closest recorded checkpoint.
export function replayScene(file){
 if(file?.version!==2)return null
 const {events,keyframes}=file
 let at=-1,next=0,blocks,shots,gear,flags,effects,tiles=[],dirty=true,metadata
 function clear(){
  blocks=new Map();shots=new Map();gear=[];flags=[];metadata=[];effects=new Map();dirty=true
 }
 function apply({kind,data:d,tick}){
  const [a,b,c]=d
  switch(kind){
   case 'block':blocks.set([a,b,c].join(','),d);dirty=true;break
   case 'reset':blocks.clear();dirty=true;break
   case 'shot':shots.set(a,d);break
   case 'remove':shots.delete(a);break
   case 'gear':gear[a]=d;break
   case 'flags':flags[a]=d;break
   case 'metadata':if(Array.isArray(b)&&b[0]===0)metadata[a]=b[2];break
   case 'effect':effects.set(a+':'+b,{d,tick});break
  }
 }
 return {
  sounds(from,to){
    return events.slice(after(events,from),after(events,to)).filter(e=>e.kind==='sound').slice(-8)
  },
  seek(t){
   if(at<0||t<at||t-at>100){
    clear()
    const checkpoint=keyframes[after(keyframes,t)-1]
    if(checkpoint)for(const e of checkpoint.state)apply(e)
    next=checkpoint?after(events,checkpoint.tick):0
   }
   while(next<events.length&&events[next].tick<=t)apply(events[next++])
   at=t
   if(dirty){tiles=[...blocks.values()];dirty=false}
   const poses=file.players.map((name,i)=>({name,gear:gear[i],flags:flags[i],burning:!!(metadata[i]&1),effects:[],actionAt:-1000,hurtAt:-1000}))
   for(const {d,tick} of effects.values())if(d[3]>t-tick)poses[d[0]].effects.push(d)
   const particles=[]
   for(let j=after(events,t-14);j<next;j++){
    const {tick,kind,data}=events[j]
    if(kind==='swing')poses[data[0]].actionAt=1+tick*50
    if(kind==='hurt')poses[data[0]].hurtAt=1+tick*50
    if(kind==='knockback'){poses[data[0]].impulse=data.slice(1,4);poses[data[0]].impulseAt=1+tick*50}
    if(kind==='impact'&&data[0]===48&&Array.isArray(data[1])&&data[1].length===17){
     const payload=new DataView(Uint8Array.from(data[1]).buffer)
     const pos=payload.getBigInt64(4)
     const x=Number(pos>>38n),z=Number(BigInt.asIntN(26,pos>>12n)),y=Number(BigInt.asIntN(12,pos))
     particles.push({age:t-tick,data:[x+.5,y+.5,z+.5,72]})
    }
    if(kind==='particle')particles.push({age:t-tick,data})
   }
   return {tiles,shots:[...shots.values()],poses,particles:particles.slice(-64),tick:t}
  }
 }
}
