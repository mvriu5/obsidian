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

export function capture(clip,state,now=Date.now()){
 const {connected,players,guests,run,metrics,events}=state
 const frame={at:Math.max(now,(clip.frames.at(-1)?.at||0)+1),data:{connected,players,guests,run,metrics,events:events.slice(-10)}}
 const size=new Blob([JSON.stringify(frame)]).size+1
 if(clip.frames.length>=2400||clip.bytes+size>maxBytes-1024)return false
 clip.frames.push(frame)
 clip.bytes+=size
 return true
}
