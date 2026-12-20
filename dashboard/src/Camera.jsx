import React,{useEffect,useRef,useState} from 'react'
import {Maximize,Minus,Plus,RotateCcw} from 'lucide-react'

export default function Camera({match,roster,sandbox,replayAt,followName}){
 const time=useRef(replayAt)
 time.current=replayAt
 const host=useRef(null), camera=useRef(null), pointer=useRef(null)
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
  const rows=roster.flatMap((p,i)=>{
   if(!p)return []
   const sample=observed?.find(q=>q.name===p.name&&q.map===match.map&&q.arena&&q.kit===match.kit)
   return [{...sample,...p,pos:sample?.pos??p.pos??[p.x,p.y,p.z],kit:match.kit.toLowerCase(),team:p.team??(match.teams?1+i%2:0)}]
  })
  try{
   if(!rows.length&&match.mapIndex!==-1){camera.current.stop();return}
   if(!camera.current.start(match.mapIndex+1,match.startTick,rows,match.scene))throw Error()
  }catch{
   camera.current.stop()
   setError('WebGL ist nicht verfügbar. Wechsle zur Karte.')
  }
 },[ready,error,match,roster,observed])
 useEffect(()=>{
  if(ready&&!error&&followName!=null)camera.current?.follow(followName)
 },[ready,error,followName])
 function drag(e){
  const pt=pointer.current
  if(!pt||pt.id!==e.pointerId)return
  camera.current?.turn(e.clientX-pt.x,e.clientY-pt.y)
  pt.x=e.clientX;pt.y=e.clientY
 }
 return <div ref={host} className="camera">
  {sandbox&&<iframe hidden ref={bridge} title="Kameradaten" src="http://127.0.0.1:8765/camera-feed"/>}
  <div className="viewport" onPointerDown={e=>{
   pointer.current={x:e.clientX,y:e.clientY,id:e.pointerId}
   e.currentTarget.setPointerCapture(e.pointerId)
  }} onPointerMove={drag} onLostPointerCapture={()=>pointer.current=null}>
   <canvas id="stage"/><canvas id="view"/>
   {(error||!ready||(match.mapIndex!==-1&&!roster.some(Boolean)))&&<span role="status">{error||(!ready?'Kamera lädt …':'Keine Spieler im Bild')}</span>}
  </div>
  <div className="cameraTools">
   <select id="tracking" aria-label="Kamerafokus" onChange={e=>camera.current?.follow(e.target.value)}/>
   {replayAt!=null&&roster.length<=2&&roster.map(p=>p&&<button key={p.name} onClick={()=>camera.current?.follow('pov:'+p.name)}>Ego · {p.name}</button>)}
   <div id="camBar"/>
   <button aria-label="Vergrößern" onClick={()=>camera.current?.zoomBy(.8)}><Plus size={16}/></button>
   <button aria-label="Verkleinern" onClick={()=>camera.current?.zoomBy(1.25)}><Minus size={16}/></button>
   <button aria-label="Zurücksetzen" onClick={()=>camera.current?.zoomBy(0)}><RotateCcw size={16}/></button>
   <button aria-label="Vollbild" onClick={()=>document.fullscreenElement?document.exitFullscreen():host.current.requestFullscreen?.()}><Maximize size={16}/></button>
  </div>
 </div>
}
