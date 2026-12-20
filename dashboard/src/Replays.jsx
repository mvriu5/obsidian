import React,{useEffect,useRef,useState} from 'react'
import {format,maxBytes,save,validate} from './clips.mjs'
import {StartSandbox,Diagnostics} from './Studio'
import {maps,Radar} from './Matches'
import Camera from './Camera'
import {Head} from './Head'

const seconds=ms=>(ms/1000).toFixed(1).replace('.',',')+' s'
function Player({frames}){
 const [index,seek]=useState(0),[speed,rate]=useState(1),[playing,play]=useState(false)
 const [arena,pick]=useState(''),[three,show]=useState(true)
 const frame=frames[index],last=frames.length-1
 const rows=[...frame.data.players,...frame.data.guests]
 const arenas=[...new Set(rows.filter(r=>r.arena&&r.pos).map(r=>r.arena))]
 const selected=arenas.includes(arena)?arena:arenas[0]
 const roster=rows.filter(p=>p.arena===selected&&p.pos&&p.status!=='Zuschauer').map((p,id)=>({...p,id,x:p.pos[0],y:p.pos[1],z:p.pos[2]}))
 const map=roster[0]?.map,mapIndex=maps.findIndex(m=>m[0]===map)
 const match={mapIndex,map,kit:roster[0]?.kit||'',startTick:selected,teams:roster.some(r=>r.team)}
 useEffect(()=>{
  if(!playing)return
  let i=index,handle
  const start=performance.now(),at=frames[i].at
  function tick(now){
   const cursor=at+(now-start)*speed
   while(i<last&&frames[i+1].at<=cursor)i++
   seek(i)
   if(i===last)play(false)
   else handle=requestAnimationFrame(tick)
  }
  handle=requestAnimationFrame(tick)
  return ()=>cancelAnimationFrame(handle)
 },[playing,speed,frames])
 function jump(i){play(false);seek(Math.min(last,Math.max(0,i)))}
 return <div className="studio">
  <div className="pane studio">
   <div className="flex">
    <strong>{map||'Lobby'} · {roster.length} Spieler</strong>
    {arenas.length>1&&<select value={selected} aria-label="Arena" onChange={e=>pick(e.target.value)}>{arenas.map(a=><option key={a}>{a}</option>)}</select>}
    {mapIndex>=0&&<button className="btn push" onClick={()=>show(!three)}>{three?'Karte':'3D-Kamera'}</button>}
   </div>
   {mapIndex>=0&&selected?(three?<Camera key={selected} match={match} roster={roster} replayAt={frame.at}/>:<Radar index={mapIndex} roster={roster} m={match} onPlayer={()=>{}}/>):
    <div className="replayLobby"><img src="/maps/0.png" alt="Lobby"/><span>Kein Duell in diesem Moment</span></div>}
   <input type="range" min="0" max={last} value={index} aria-label="Zeitleiste" onChange={e=>jump(+e.target.value)}/>
   <div className="flex">
    <button className="btn" aria-label="Vorheriges Bild" disabled={!index} onClick={()=>jump(index-1)}>‹</button>
    <button className="btn primary" disabled={!last} onClick={()=>{if(index===last)seek(0);play(!playing)}}>{playing?'Pause':'Abspielen'}</button>
    <button className="btn" aria-label="Nächstes Bild" disabled={index===last} onClick={()=>jump(index+1)}>›</button>
    <select aria-label="Geschwindigkeit" value={speed} onChange={e=>rate(+e.target.value)}>{[.25,.5,1,1.5,2,4].map(v=><option key={v} value={v}>{v}×</option>)}</select>
    <span className="push mono">{seconds(frame.at-frames[0].at)} / {seconds(frames[last].at-frames[0].at)}</span>
   </div>
   <div className="flex">{(selected?roster:rows).map(p=><span className="flex" key={p.name}><Head name={p.name} size={23}/>{p.name} · {p.hp??'–'} HP</span>)}</div>
   <p>{frame.data.metrics.tps??'–'} TPS · {frame.data.metrics.mspt??'–'} ms · {frame.data.metrics.memoryMiB??'–'} MiB</p>
  </div>
  <Diagnostics state={frame.data} replay/>
 </div>
}
export default function Replays({studio,data,act}){
 const {state,clip,recording,record,notify}=studio
 const input=useRef(null)
 const [revision,refresh]=useState(0),[loading,load]=useState(false)
 const frames=clip.current.frames
 const replace=()=>!frames.length||window.confirm('Bisherigen Clip ersetzen? Nicht exportierte Daten gehen verloren.')
 async function read(e){
  const file=e.target.files[0];e.target.value=''
  if(!file)return
  load(true)
  try{
   if(file.size>maxBytes)throw Error('Maximal 24 MiB pro Replay.')
   const next=validate(JSON.parse(await file.text()))
   if(!replace())return
   clip.current={frames:next,bytes:file.size}
   refresh(v=>v+1)
  }catch{notify('Ungültiger Clip. Erwartet wird eine Obsidian-JSON-Datei bis 24 MiB.',true)}
  finally{load(false)}
 }
 return <div className="studio">
  <section className="pane studio">
   <div className="flex"><h3>{recording?'Aufnahme läuft':'Replay-Studio'}</h3>
    <button className={'btn push '+(recording?'danger':'primary')} disabled={loading||(!recording&&!state?.serverReady)} onClick={()=>{
     if(recording)return record(false)
     if(!replace())return
     clip.current={frames:[],bytes:0};record(true)
    }}>{recording?'Aufnahme beenden':'● Aufnehmen'}</button>
    <button className="btn" disabled={recording||loading} onClick={()=>input.current.click()}>Importieren</button>
    <input type="file" hidden ref={input} accept=".json,application/json" onChange={read}/>
    <button className="btn" disabled={recording||!frames.length||loading} onClick={()=>save({format,frames},'replay')}>Exportieren</button>
   </div>
   <p>{recording?frames.length+' / 2400 Bilder · '+(clip.current.bytes/1048576).toFixed(1)+' MiB · Tab sichtbar lassen.':'Aufnahmen erfassen Testduelle. Exportiere den Clip vor dem Neuladen oder Schließen. Er enthält Spielernamen und Ereignisse.'}</p>
  </section>
  {!recording&&frames.length>0&&<Player key={revision} frames={frames}/>}
  {!data.labRunning?<StartSandbox data={data} act={act}/>:state&&<Diagnostics state={state}/>}
 </div>
}
