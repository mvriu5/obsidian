import React,{useState,useRef,useEffect} from 'react'
import {Map,Box,Minus,Plus,LocateFixed,MoveRight} from 'lucide-react'
import Camera from './Camera'
import {Head} from './Head'
import './WorldStudio.css'

const lobby={mapIndex:-1,map:'Astral Court',kit:'sumo',startTick:'lobby'}
const color=name=>/grass|leaves|moss/.test(name)?'#598976':/sand|gold/.test(name)?'#be9965':/water|ice/.test(name)?'#4276b4':/lava/.test(name)?'#dc7545':/wood|log|planks|dirt/.test(name)?'#886552':/snow|quartz/.test(name)?'#b4bdce':'#65667c'
function PlayerMap({world,rows,pick,selected,drag}){
 const [x,,z]=world.spawn||[0,64,0],plaza=world.name==='lobby'
 const extent=()=>Math.max(plaza?72:36,...rows.map(p=>Math.max(Math.abs(x-p.x),Math.abs(z-p.z))+5))
 const [view,set]=useState(()=>({x,z,r:extent()}))
 const surface=useRef(),start=useRef()
 const follow=rows.find(p=>p.id===selected)
 const cx=follow?.x??view.x,cz=follow?.z??view.z
 const left=n=>50+(n-cx)*50/view.r,top=n=>50+(n-cz)*50/view.r
 function zoom(k){set({...view,r:Math.max(4,Math.min(30000000,view.r*k))})}
 useEffect(()=>{
  const g=surface.current.getContext('2d')
  g.clearRect(0,0,800,800)
  const size=(world.step||1)*400/view.r
  for(const [a,,b,name] of world.map||[]){
   if(!name||name==='air')continue
   g.fillStyle=color(name)
   g.fillRect(left(a)*8,top(b)*8,size+.6,size+.6)
  }
 },[world,cx,cz,view.r])
 return <div className="wsMap">
  <div className="wsPlane" onPointerDown={e=>{
   if(e.target.closest('button'))return
   start.current=[e.clientX,e.clientY,cx,cz]
   pick(null);set({...view,x:cx,z:cz})
   e.currentTarget.setPointerCapture(e.pointerId)
  }} onLostPointerCapture={()=>start.current=null} onPointerMove={e=>{
   if(!start.current)return
   const [u,v,a,b]=start.current,k=2*view.r/e.currentTarget.clientWidth
   set({...view,x:a+(u-e.clientX)*k,z:b+(v-e.clientY)*k})
  }}>
   <canvas width="800" height="800" ref={surface}/>
   {plaza&&<img draggable={false} src="/maps/0-top.png" alt="Astral Court" style={{left:left(-66)+'%',top:top(-67)+'%',width:1013/7.6119402985*50/view.r+'%'}}/>}
   <i title="Spawn" style={{left:left(x)+'%',top:top(z)+'%'}}/>
   {rows.map(p=><button key={p.id} title={p.name} aria-label={p.name} aria-pressed={selected===p.id}
    style={{left:left(p.x)+'%',top:top(p.z)+'%'}} onClick={()=>pick(p.id)} {...drag(p)}><Head name={p.name} size={25}/></button>)}
  </div>
  <div className="flex">
   <button className="btn" aria-label="Vergrößern" onClick={()=>zoom(.6)}><Plus size={16}/></button>
   <button className="btn" aria-label="Verkleinern" onClick={()=>zoom(1.67)}><Minus size={16}/></button>
   <button className="btn" aria-label="Alle anzeigen" onClick={()=>{pick(null);set({x,z,r:extent()})}}><LocateFixed size={16}/></button>
   <small>N ↑ · X {Math.round(cx)} / Z {Math.round(cz)} · {Math.round(view.r*2)} Blöcke</small>
  </div>
 </div>
}
export function WorldStudio({data,act}){
 const [name,choose]=useState('lobby'),[three,mode]=useState(true),[id,pick]=useState(null)
 const [over,hover]=useState(''),[target,aim]=useState(''),[pending,busy]=useState(false)
 const world=data.worlds.find(w=>w.name===name)||data.worlds[0]
 if(!world)return null
 const rows=data.players.filter(p=>p.world===world.name),player=rows.find(p=>p.id===id)
 const admin=data.operations?.role==='admin',plaza=world.name==='lobby'
 const destinations=data.worlds.filter(w=>(!w.arena||!data.practiceEnabled)&&w.name!==world.name)
 function drag(p){return {draggable:admin&&!pending,onDragStart:e=>{
  e.dataTransfer.effectAllowed='move'
  e.dataTransfer.setData('application/x-obsidian-player',String(p.id))
  pick(p.id);aim('')
 },onDragEnd:()=>hover('')}}
 async function transfer(){
  if(!player||pending||!admin||!destinations.some(w=>w.name===target))return
  busy(true)
  try{if(await act('move',{id:player.id,world:target})){pick(null);aim('');choose(target)}}finally{busy(false)}
 }
 return <section className="pane ws">
  <div className="flex">
   <h3>Live · {world.name}</h3>
   <select aria-label="Welt anzeigen" value={world.name} onChange={e=>{choose(e.target.value);pick(null);aim('')}}>{data.worlds.map(w=><option key={w.name} value={w.name}>{w.name} · {w.players}</option>)}</select>
   {plaza&&<button className="btn push" onClick={()=>mode(!three)}>{three?<><Map size={16}/>Karte</>:<><Box size={16}/>3D-Lobby</>}</button>}
  </div>
  <div className="wsGrid">
   {plaza&&three?<Camera match={lobby} roster={rows} followName={player?.name??''}/>:<PlayerMap key={world.name} world={world} rows={rows} pick={pick} selected={id} drag={drag}/>}
   <aside>
    <strong>{rows.length} online</strong>
    <div className="wsList">{rows.map(p=><button key={p.id} aria-pressed={p.id===id} {...drag(p)} onClick={()=>{pick(p.id===id?null:p.id);aim('')}}>
     <Head name={p.name}/><span>{p.name}<small>{[p.x,p.y,p.z].map(Math.floor).join(' · ')}</small></span>
    </button>)}</div>
    {admin&&rows.length>0&&destinations.length>0&&<>
     <small>Spieler auf eine Zielwelt ziehen oder beide auswählen.</small>
     <div className="wsTargets">{destinations.map(w=><button key={w.name} className="btn" aria-pressed={target===w.name||over===w.name}
      onDragOver={e=>{if(e.dataTransfer.types.includes('application/x-obsidian-player')){e.preventDefault();hover(w.name)}}}
      onDragLeave={()=>hover('')} onDrop={e=>{
       e.preventDefault();hover('')
       const p=rows.find(row=>String(row.id)===e.dataTransfer.getData('application/x-obsidian-player'))
       if(p){pick(p.id);aim(w.name)}
      }} onClick={()=>aim(w.name)}>{w.name}</button>)}</div>
     {player&&target&&<button className="btn primary" disabled={pending} onClick={transfer}>{player.name} <MoveRight size={15}/>{target}</button>}
    </>}
   </aside>
  </div>
 </section>
}
