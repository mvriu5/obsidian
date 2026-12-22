import React,{useEffect,useMemo,useRef,useState} from 'react'
import {archiveBytes,replayScene,format,maxBytes,save,validate,frameAt,isReplayId,serverClip} from './clips.mjs'
import {ArrowLeft,ChevronRight,Copy,Film,Trophy} from 'lucide-react'
import {StartSandbox,Diagnostics} from './Studio'
import {maps,Radar} from './Matches'
import Camera from './Camera'
import {Head} from './Head'

const seconds=ms=>(ms/1000).toFixed(1).replace('.',',')+' s'
function Archive({rows,go}){
 const [query,search]=useState(''),[limit,more]=useState(6)
 const key=query.trim().toLowerCase()
 const matches=rows.filter(r=>[r.id,r.map,r.kit,...r.players].some(s=>s.toLowerCase().includes(key)))
 return <section className="studio pane">
  <div className="flex">
   <Film size={19}/><h3>Serverarchiv · {rows.length}</h3>
   <input type="search" className="push" aria-label="Archiv durchsuchen" value={query} placeholder="Spieler, Karte, Kit oder ID" onChange={e=>{search(e.target.value);more(6)}}/>
   {isReplayId(key)&&!matches.length&&<button className="btn" onClick={()=>go('replays',key)}>ID öffnen</button>}
  </div>
  {matches.slice(0,limit).map(r=><button className="replayRow" key={r.id} onClick={()=>go('replays',r.id)}>
   <img alt="" loading="lazy" src={'/maps/'+(r.mapIndex+1)+'.png'}/>
   <span><b>{r.players.join(' vs. ')}</b><small>{r.map} · {r.kit} · {r.ranked?'Ranked':'Unranked'} · {seconds(r.ticks*50)}</small></span>
   <span>{r.winner&&<span className="flex"><Trophy size={14} color="#ffcc72"/>{r.winner}</span>}
    <small>{new Date(r.created*1000).toLocaleString('de-DE',{dateStyle:'short',timeStyle:'short'})}</small></span>
   <ChevronRight size={17}/>
  </button>)}
  {!matches.length&&<p>{rows.length?'Keine passenden Aufnahmen.':'Noch keine gespeicherten Matches. Nach dem ersten aufgezeichneten Duell erscheint hier das Replay.'}</p>}
  {matches.length>limit&&<button className="btn" onClick={()=>more(limit+12)}>Weitere anzeigen · {matches.length-limit} übrig</button>}
 </section>
}

function ArchivePlayer({id,initialTick,token,go,notify}){
 const [result,set]=useState(null),[attempt,retry]=useState(0)
 useEffect(()=>{
  if(!isReplayId(id)){set({error:'Ungültige Replay-ID.'});return}
  const controller=new AbortController()
  set(null)
  async function load(){
   const headers={'X-Obsidian-Session':sessionStorage.getItem('obsidian-session')||'','X-Obsidian-Token':token}
   const res=await fetch('/api/replay?id='+id,{headers,signal:controller.signal,cache:'no-store'})
   if(res.status===404)return set({error:'Dieses Replay ist nicht mehr im Archiv.'})
   if(!res.ok||Number(res.headers.get('content-length'))>archiveBytes)throw Error()
   const file=await res.json()
   if(file.id!==id)throw Error()
   // Review marks are optional. The clip still plays without them.
   const marks=await fetch('/api/cases?replay='+id,{headers,signal:controller.signal,cache:'no-store'})
    .then(r=>r.ok?r.json():[]).catch(()=>[])
   set({archive:{...file,highlights:[...file.highlights,...marks].sort((a,b)=>a.tick-b.tick)},source:file,frames:serverClip(file)})
  }
  load().catch(()=>{if(!controller.signal.aborted)set({error:'Replay konnte nicht geladen werden. Prüfe Verbindung und Zugriffsrechte.'})})
  return ()=>controller.abort()
 },[id,token,attempt])
 async function copy(){
  try{await navigator.clipboard.writeText(id);notify('Replay-ID kopiert. Im Serverarchiv einfügen.')}
  catch{window.prompt('Replay-ID zum Kopieren',id)}
 }
 return <div className="studio">
  <section className="flex pane">
   <button className="btn" onClick={()=>go('replays')}><ArrowLeft size={16}/>Archiv</button>
   {result?.archive&&<>
    <strong>{result.archive.kit} · {result.archive.players.join(' vs. ')}</strong>
    <button className="btn mono push" title="Replay-ID kopieren" onClick={copy}><Copy size={15}/>{id}</button>
    <button className="btn" onClick={()=>save(result.source,'replay-'+id)}>Exportieren</button>
   </>}
   {!result&&<p role="status">Replay wird geladen …</p>}
   {result?.error&&<><p role="alert">{result.error}</p>{isReplayId(id)&&<button className="btn" onClick={()=>retry(attempt+1)}>Erneut versuchen</button>}</>}
  </section>
  {result?.frames&&<Player {...result} initialTick={initialTick}/>}
 </div>
}
// Synthesize short, unobtrusive cues from the recorded sound events.
// An explicit user gesture is required. No game assets or remote requests.
function playCue(ctx,[key,x,y,z],listener){
 const kind=String(key).toLowerCase()
 const step=/step|^14[1-5]/.test(kind)
 const chime=/level|pickup|654|942/.test(kind)
 const swish=/arrow|bow|throw|cast|splash|pearl|473|436|^67$/.test(kind)
 const freq=step?105:chime?730:swish?420:170
 const osc=ctx.createOscillator(),gain=ctx.createGain(),pan=ctx.createStereoPanner()
 const time=ctx.currentTime,decay=step?.07:chime?.25:.14
 const [a,b,c]=listener||[x,y,z]
 const distance=Math.hypot(x-a,y-b,z-c)
 pan.pan.value=Math.max(-1,Math.min(1,(x-a)/16))
 osc.type=chime?'sine':'triangle'
 osc.frequency.setValueAtTime(freq,time)
 osc.frequency.exponentialRampToValueAtTime(chime?freq*1.5:freq*.28,time+decay)
 gain.gain.setValueAtTime((step?.035:.09)/(1+distance*.09),time)
 gain.gain.exponentialRampToValueAtTime(.0001,time+decay)
 osc.connect(gain).connect(pan).connect(ctx.destination);osc.start(time);osc.stop(time+decay)
}

const itemLabel=name=>String(name||'air').replace(/^minecraft:/,'').replaceAll('_',' ').replace(/^air$/,'Leere Hand')
function Gear({pose}){
 const gear=pose.gear
 if(!gear)return null
 const slots=gear[5]?.slots||[]
 const [,sprint,using,block]=pose.flags||[]
 return <details className="gearDetails">
  <summary>{pose.name} · {itemLabel(gear[1])} · {gear[3]??0} Rüstung {block?'· Blocken':using?'· Benutzen':sprint?'· Sprint':''}</summary>
  <div className="gearSlots">{slots.map(({slot,stack})=><span key={slot} data-held={slot===36+gear[4]}>
   <b>{slot===45?'Nebenhand':slot<=8?'Rüstung':slot>=36?'Slot '+(slot-35):'Inventar'}</b> {itemLabel(stack.item)} ×{stack.count}
  </span>)}</div>
  {pose.effects.map(([,id,amp])=><small key={id}>Effekt {id} · Stufe {amp+1} </small>)}
 </details>
}
function Player({frames,archive,initialTick}){
 const [index,seek]=useState(()=>Number.isFinite(initialTick)?frameAt(frames,initialTick-40):0),[speed,rate]=useState(1),[playing,play]=useState(false)
 const [arena,pick]=useState(''),[three,show]=useState(true)
 const [allHits,filter]=useState(false)
 const highlights=useMemo(()=>archive?.highlights.filter(e=>allHits||e.kind!=='hit')
   .map(e=>({...e,index:frameAt(frames,e.tick)}))||[],[archive,frames,allHits])
 const frame=frames[index],last=frames.length-1
 const timeline=useMemo(()=>replayScene(archive),[archive])
 const scene=useMemo(()=>timeline?.seek(frame.tick),[timeline,frame.tick])
 const audio=useRef(null),previous=useRef(-1),[sound,enable]=useState(false)
 useEffect(()=>()=>{audio.current?.close();audio.current=null},[])
 function toggleSound(){
  if(!sound){audio.current??=new AudioContext();audio.current.resume()}
  enable(!sound)
 }
 useEffect(()=>{
  const from=previous.current
  previous.current=frame.tick
  if(!timeline||!playing||!sound||!audio.current||from<0||frame.tick-from>12)return
  for(const cue of timeline.sounds(from,frame.tick))playCue(audio.current,cue.data,frame.data.players[0]?.pos)
 },[timeline,frame,playing,sound])
 const rows=[...frame.data.players,...frame.data.guests]
 const arenas=[...new Set(rows.filter(r=>r.arena&&r.pos).map(r=>r.arena))]
 const selected=arenas.includes(arena)?arena:arenas[0]
 const roster=rows.filter(p=>p.arena===selected&&p.pos&&p.status!=='Zuschauer').map((p,id)=>({...p,...scene?.poses[p.source],id,x:p.pos[0],y:p.pos[1],z:p.pos[2]}))
 const map=roster[0]?.map,mapIndex=maps.findIndex(m=>m[0]===map)
 const match={scene,mapIndex,map,kit:roster[0]?.kit||'',startTick:selected,teams:roster.some(r=>r.team)}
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
 function toggle(){if(index===last)seek(0);play(!playing)}
 return <div className="studio">
  <div className="pane studio">
   <div className="flex">
    <strong>{map||'Lobby'} · {roster.length} Spieler</strong>
    {arenas.length>1&&<select value={selected} aria-label="Arena" onChange={e=>pick(e.target.value)}>{arenas.map(a=><option key={a}>{a}</option>)}</select>}
    {mapIndex>=0&&<button className="btn push" onClick={()=>show(!three)}>{three?'Karte':'3D-Kamera'}</button>}
   </div>
   {mapIndex>=0&&selected?(three?<Camera key={selected} match={match} roster={roster} replayAt={frame.at}/>:<Radar index={mapIndex} roster={roster} m={match} onPlayer={()=>{}}/>):
    <div className="replayLobby"><img src="/maps/0.png" alt="Lobby"/><span>Kein Duell in diesem Moment</span></div>}
   <div className="replayTrack">
    <input type="range" min="0" max={last} value={index} aria-label="Zeitleiste" onChange={e=>jump(+e.target.value)}/>
    {highlights.map((h,i)=><i key={i} data-kind={h.kind} style={{left:(100*h.index/(last||1))+'%'}}/>)}
   </div>
   <div className="flex">
    <button className="btn" aria-label="Vorheriges Bild" disabled={!index} onClick={()=>jump(index-1)}>‹</button>
    <button className="btn primary" disabled={!last} onClick={toggle}>{playing?'Pause':'Abspielen'}</button>
    <button className="btn" aria-label="Nächstes Bild" disabled={index===last} onClick={()=>jump(index+1)}>›</button>
    <select aria-label="Geschwindigkeit" value={speed} onChange={e=>rate(+e.target.value)}>{[.1,.25,.5,1,1.5,2,4].map(v=><option key={v} value={v}>{v}×</option>)}</select>
    {timeline&&typeof AudioContext!=='undefined'&&<button className="btn" aria-pressed={sound} title="Synthetische Töne für aufgezeichnete Spielgeräusche" onClick={toggleSound}>{sound?'Ton an':'Ton aus'}</button>}
    {archive&&<span className="mono">Tick {frame.tick}</span>}
    <span className="push mono">{seconds(frame.at-frames[0].at)} / {seconds(frames[last].at-frames[0].at)}</span>
   </div>
   <div className="flex">{(selected?roster:rows).map(p=><span className="flex" key={p.name}><Head name={p.name} size={23}/>{p.name} · {p.hp??'–'} HP {archive&&'· '+p.hits+' Treffer'}</span>)}</div>
   {scene&&<><div className="flex"><small>{scene.tiles.length} Blockänderungen · {scene.shots.length} Flugobjekte</small>{sound&&<small>Ton synthetisiert</small>}</div>
    {scene.poses.map(p=><Gear key={p.name} pose={p}/>)}</>}
   {!archive&&<p>{frame.data.metrics.tps??'–'} TPS · {frame.data.metrics.mspt??'–'} ms · {frame.data.metrics.memoryMiB??'–'} MiB</p>}
  </div>
  {archive?<section className="pane studio">
   <div className="flex"><h3>Highlights</h3>
    {archive.winner&&<span className="flex"><Trophy size={15} color="#ffcc72"/>{archive.winner}</span>}
    <label className="check push"><input type="checkbox" checked={allHits} onChange={e=>filter(e.target.checked)}/>Auch einzelne Treffer</label>
   </div>
   <div className="flex replayEvents">
    {highlights.map((h,i)=><button className="btn" key={i} data-kind={h.kind} aria-pressed={index===h.index} onClick={()=>jump(h.index)}>
     <span className="mono">{seconds(frames[h.index].at-frames[0].at)}</span>
     <b>{{kill:'K. o.',combo:'Combo',hit:'Treffer',flag:'Hinweis',report:'Meldung'}[h.kind]}</b> {h.case?<span title={h.reason}>{h.player} · {h.kind==='flag'?h.check:h.reason}</span>:<>{h.player} → {h.target}</>}
    </button>)}
    {!highlights.length&&<p>{allHits?'Keine Treffer aufgezeichnet.':'Keine Combos oder K. o. aufgezeichnet.'}</p>}
   </div>
  </section>:<Diagnostics state={frame.data} replay/>}
 </div>
}
export default function Replays({studio,data,act,go,focusId}){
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
   if(file.size>archiveBytes)throw Error('Maximal 64 MiB pro Replay.')
   const parsed=JSON.parse(await file.text())
   const archive=parsed?.format===format?null:parsed
   if(!archive&&file.size>maxBytes)throw Error()
   const next=archive?serverClip(archive):validate(parsed)
   if(!replace())return
   clip.current={frames:next,archive,bytes:file.size}
   refresh(v=>v+1)
  }catch{notify('Ungültiger Clip. Erwartet wird eine Obsidian-JSON-Datei bis 64 MiB.',true)}
  finally{load(false)}
 }
 const restricted=data.operations?.role==='viewer'
 if(focusId&&!restricted)return <div className="studio">
  {recording&&<button className="btn danger" onClick={()=>record(false)}>● Lokale Aufnahme beenden</button>}
  <ArchivePlayer key={focusId} id={focusId.split('?')[0]} initialTick={Number(new URLSearchParams(focusId.split('?')[1]).get('tick')??NaN)} token={data.token} go={go} notify={notify}/>
 </div>
 return <div className="studio">
  {restricted?<section className="flex pane">
   <p>Für das Serverarchiv brauchst du Moderator- oder Administratorrechte.</p>
   <button className="btn" onClick={()=>go('roles')}>Zur Anmeldung</button>
  </section>:<Archive rows={data.replays||[]} go={go}/>}
  <section className="pane studio">
   <div className="flex"><h3>{recording?'Aufnahme läuft':'Lokale Clips'}</h3>
    <button className={'btn push '+(recording?'danger':'primary')} disabled={loading||(!recording&&!state?.serverReady)} onClick={()=>{
     if(recording)return record(false)
     if(!replace())return
     clip.current={frames:[],bytes:0};record(true)
    }}>{recording?'Aufnahme beenden':'● Aufnehmen'}</button>
    <button className="btn" disabled={recording||loading} onClick={()=>input.current.click()}>Importieren</button>
    <input type="file" hidden ref={input} accept=".json,application/json" onChange={read}/>
    <button className="btn" disabled={recording||!frames.length||loading} onClick={()=>save(clip.current.archive||{format,frames},'replay')}>Exportieren</button>
   </div>
   <p>{recording?frames.length+' / 2400 Bilder · '+(clip.current.bytes/1048576).toFixed(1)+' MiB · Tab sichtbar lassen.':'Aufnahmen erfassen Testduelle. Exportiere den Clip vor dem Neuladen oder Schließen. Er enthält Spielernamen und Ereignisse.'}</p>
  </section>
  {!recording&&frames.length>0&&<Player key={revision} frames={frames} archive={clip.current.archive}/>}
  {!data.labRunning?<StartSandbox data={data} act={act}/>:state&&<Diagnostics state={state}/>}
 </div>
}
