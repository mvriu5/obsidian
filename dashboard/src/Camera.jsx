import React,{useEffect,useRef,useState} from 'react'
import {ArrowDown,ArrowLeft,ArrowRight,ArrowUp,ChevronsDown,ChevronsUp,Maximize,Minus,Plus,RotateCcw} from 'lucide-react'
import {liveRows,nextScene} from './scene.mjs'

const keys={KeyW:'forward',KeyS:'back',KeyA:'left',KeyD:'right',Space:'up',ShiftLeft:'down',ShiftRight:'down'}
const arrows={ArrowLeft:[-24,0],ArrowRight:[24,0],ArrowUp:[0,-24],ArrowDown:[0,24]}
const pad=[['left','Nach links',ArrowLeft],['forward','Vorwärts',ArrowUp],['back','Rückwärts',ArrowDown],['right','Nach rechts',ArrowRight],['up','Steigen',ChevronsUp],['down','Sinken',ChevronsDown]]

export default function Camera({match,roster,sandbox,live,replayAt,followName}){
 const time=useRef(replayAt)
 time.current=replayAt
 const host=useRef(null), camera=useRef(null), viewport=useRef(null), pointers=useRef(new Map())
 const bridge=useRef(null)
 const [observed,observe]=useState(null)
 useEffect(()=>{
  if(!sandbox)return
  function receive(event){
   if(event.origin!=='http://127.0.0.1:8765'||event.source!==bridge.current?.contentWindow||event.data?.channel!=='camera')return
   observe(event.data.rows)
  }
  window.addEventListener('message',receive)
  return ()=>window.removeEventListener('message',receive)
 },[sandbox])
 const [mode,setMode]=useState(''),[scene,setScene]=useState(null)
 useEffect(()=>{
  if(!live)return
  let closed=false,timer,last=null
  async function poll(){
   let wait=100
   if(document.hidden)wait=1000
   else try{
    const res=await fetch('/api/scene?match='+match.id+'&rev='+(last?.rev??0),{cache:'no-store',signal:AbortSignal.timeout(3000)})
    if(!res.ok)throw Error()
    last=nextScene(last,await res.json(),match.startTick)
    if(!closed)setScene(last)
   }catch{wait=1000;last=null;if(!closed)setScene(null)}
   if(!closed)timer=setTimeout(poll,wait)
  }
  poll()
  return ()=>{closed=true;clearTimeout(timer);setScene(null)}
 },[live,match.id,match.startTick])
 const [ready,setReady]=useState(false),[error,setError]=useState('')
 useEffect(()=>{
  let disposed=false
  const root=host.current
  import('/camera.js').then(({createCamera})=>{
   if(disposed)return
   camera.current=createCamera(root,()=>time.current)
   setReady(true)
  }).catch(()=>{if(!disposed)setError('Kamera konnte nicht geladen werden.')})
  return ()=>{
   disposed=true
   camera.current?.dispose()
   camera.current=null
  }
 },[])
 useEffect(()=>{
  if(!ready||error)return
  const rows=liveRows(scene,roster.flatMap((p,i)=>{
   if(!p)return []
   const sample=observed?.find(q=>q.name===p.name&&q.map===match.map&&q.arena&&q.kit===match.kit)
   return [{...sample,...p,pos:sample?.pos??p.pos??[p.x,p.y,p.z],kit:match.kit.toLowerCase(),team:p.team??(match.teams?1+i%2:0)}]
  }))
  try{
   if(!rows.length&&match.mapIndex!==-1){camera.current.stop();return}
   if(!camera.current.start(match.mapIndex+1,match.startTick,rows,match.scene??scene))throw Error()
   setMode(camera.current.mode())
  }catch{
   camera.current.stop()
   setError('WebGL ist nicht verfügbar. Wechsle zur Karte.')
  }
 },[ready,error,match,roster,observed,scene])
 useEffect(()=>{
  if(ready&&!error&&followName!=null)focus(followName)
 },[ready,error,followName])
 function focus(name){
  camera.current?.follow(name)
  setMode(camera.current?.mode()??'')
 }
 // React registers wheel listeners as passive, which would scroll the page.
 useEffect(()=>{
  const box=viewport.current
  const wheel=e=>{e.preventDefault();camera.current?.wheel(e.deltaY*(e.deltaMode===1?16:1))}
  box.addEventListener('wheel',wheel,{passive:false})
  return ()=>box.removeEventListener('wheel',wheel)
 },[])
 const release=()=>{for(const [name] of pad)camera.current?.press(name,false)}
 function drag(e){
  const held=pointers.current,pt=held.get(e.pointerId)
  if(!pt)return
  const gap=()=>{const [a,b]=[...held.values()];return Math.hypot(a.x-b.x,a.y-b.y)}
  if(held.size===2){
   const before=gap()
   pt.x=e.clientX;pt.y=e.clientY
   const after=gap()
   if(before>20&&after>20)camera.current?.zoomBy(before/after)
   return
  }
  if(held.size===1)camera.current?.turn(e.clientX-pt.x,e.clientY-pt.y)
  pt.x=e.clientX;pt.y=e.clientY
 }
 function key(e,on){
  if(e.ctrlKey||e.metaKey||e.altKey)return
  const move=mode==='fly:'&&keys[e.code]
  if(move){e.preventDefault();camera.current?.press(move,on)}
  else if(on&&arrows[e.code]){e.preventDefault();camera.current?.turn(...arrows[e.code])}
 }
 return <div ref={host} className="camera">
  {sandbox&&<iframe hidden ref={bridge} title="Kameradaten" src="http://127.0.0.1:8765/camera-feed"/>}
  <div ref={viewport} className="viewport" tabIndex={0} role="application" aria-label="3D-Kamera. Pfeiltasten drehen die Ansicht."
   onKeyDown={e=>key(e,true)} onKeyUp={e=>key(e,false)} onBlur={release} onPointerDown={e=>{
   pointers.current.set(e.pointerId,{x:e.clientX,y:e.clientY})
   e.currentTarget.setPointerCapture(e.pointerId)
  }} onPointerMove={drag} onLostPointerCapture={e=>pointers.current.delete(e.pointerId)}>
   <canvas id="stage"/><canvas id="view"/>
   {(error||!ready||(match.mapIndex!==-1&&!roster.some(Boolean)))&&<span role="status">{error||(!ready?'Kamera lädt …':'Keine Spieler im Bild')}</span>}
  </div>
  {mode==='fly:'&&<div className="flyPad">
   {pad.map(([name,label,Icon])=><button key={name} aria-label={label} onContextMenu={e=>e.preventDefault()}
    onPointerDown={e=>{e.currentTarget.setPointerCapture(e.pointerId);camera.current?.press(name,true)}}
    onLostPointerCapture={()=>camera.current?.press(name,false)}><Icon size={20}/></button>)}
   <small>W A S D fliegen · Leertaste hoch · Umschalt runter · Mausrad Tempo</small>
  </div>}
  <div className="cameraTools">
   <select id="tracking" aria-label="Kamerafokus" onChange={e=>focus(e.target.value)}/>
   {replayAt!=null&&roster.length<=2&&roster.map(p=>p&&<button key={p.name} onClick={()=>focus('pov:'+p.name)}>Ego · {p.name}</button>)}
   <div id="camBar"/>
   <button aria-label="Vergrößern" onClick={()=>camera.current?.zoomBy(.8)}><Plus size={16}/></button>
   <button aria-label="Verkleinern" onClick={()=>camera.current?.zoomBy(1.25)}><Minus size={16}/></button>
   <button aria-label="Zurücksetzen" onClick={()=>camera.current?.zoomBy(0)}><RotateCcw size={16}/></button>
   <button aria-label="Vollbild" onClick={()=>document.fullscreenElement?document.exitFullscreen():host.current.requestFullscreen?.()}><Maximize size={16}/></button>
  </div>
 </div>
}
