import React,{useState} from 'react'
import './CombatLab.css'

// Free flight over level terrain. Input velocities are in blocks per tick.
export function arc(c,sprint,air,speed){
 let vx=speed/(c.friction||2)+((air?c.airHorizontal:null)??c.horizontal)+(sprint?c.sprint:0)
 let vy=Math.min((air?-.12:0)/(c.frictionY||2)+((air?c.airVertical:null)??c.vertical),c.verticalLimit??c.vertical)+(sprint?c.sprintVertical??.1:0)
 return flight(vx,vy,air?1:0)
}
function flight(vx,vy,initial=0){
 let x=0,y=initial
 const pts=[[x,y]]
 for(let t=0;t<60;t++){
   const k=y+vy<0&&vy<0?y/-vy:1
   x+=vx*k;y=Math.max(0,y+vy*k);pts.push([x,y])
   if(!y)break
   vx*=.91;vy=(vy-.08)*.98
 }
 return pts
}
const fmt=(n,d=2)=>Number.isFinite(n)?n.toFixed(d):'–'
const strikeId=s=>[s.time,s.player,s.target,s.result].join('/')
const accepted=s=>['Treffer','Mehrschaden'].includes(s.result)
const target=s=>s.targetName||'#'+s.target

// Project horizontal motion onto the actual outgoing impulse. Sideways
// movement is visible separately in the overhead view.
export function trajectory(s,top=false){
 const [vx,vy,vz]=s.velocity,mag=Math.hypot(vx,vz)
 const dx=mag?vx/mag:1,dz=mag?vz/mag:0
 const model=flight(mag,vy).map(([x,y])=>top?[x*dx,x*dz]:[x,y])
 const measured=[[0,0]]
 if(s.targetPos){
  const [a,b,c]=s.targetPos
  for(const [x,y,z] of s.path||[])measured.push(top?[x-a,z-c]:[(x-a)*dx+(z-c)*dz,y-b])
 }
 return {model,measured}
}
function HitPlot({strike:s,go}){
 const [top,change]=useState(false)
 const {model,measured}=trajectory(s,top)
 const points=model.concat(measured),xs=points.map(p=>p[0]),ys=points.map(p=>p[1])
 const minX=Math.min(-.2,...xs),maxX=Math.max(1,...xs),minY=Math.min(-.2,...ys),maxY=Math.max(1,...ys)
 const width=top?Math.max(maxX-minX,(maxY-minY)*650/165):maxX-minX,height=top?width*165/650:maxY-minY
 const left=(minX+maxX-width)/2,low=(minY+maxY-height)/2
 const project=([x,y])=>[55+(x-left)/width*650,top?24+(y-low)/height*165:189-(y-low)/height*165]
 const lines=points=>points.map(p=>project(p).join(',')).join(' ')
 const [x0,y0]=project([0,0])
 return <div className="cbPlot">
  <div className="flex"><b>{s.player} → {target(s)}</b><small>{fmt(s.time/1000,2)} s · {s.result} · {fmt(s.damage)} Schaden</small>
   <button className="btn push" onClick={()=>change(!top)}>{top?'Seitenansicht':'Draufsicht'}</button>
  </div>
  <svg viewBox="0 0 760 228" role="img" aria-label="Gemessene Positionen nach dem Treffer und geschätzte Flugbahn">
   {[0,1,2,3,4].map(t=>{
    const x=left+t*width/4,y=low+t*height/4,[u,v]=project([x,y])
    return <g key={t}><path stroke="#ffffff13" d={'M55 '+v+'H705 M'+u+' 24V189'}/><text x="12" y={v+4}>{fmt(y,1)}</text><text x={u} y="212" textAnchor="middle">{fmt(x,1)}</text></g>
   })}
   <path d={'M55 '+y0+'H705 M'+x0+' 24V189'} stroke="#ffffff33"/>
   <polyline points={lines(model)} stroke="#bf9afa" strokeDasharray="6 6" strokeWidth="3" fill="none"/>
   <polyline points={lines(measured)} stroke="#62e3bc" strokeWidth="3" fill="none"/>
   {measured.map((p,i)=><circle key={i} cx={project(p)[0]} cy={project(p)[1]} r={i===measured.length-1?5:3} fill={i?'#62e3bc':'white'}><title>{(i?'Messpunkt '+i:'Treffer')+' · '+fmt(p[0])+' / '+fmt(p[1])}</title></circle>)}
  </svg>
  <div className="flex"><b style={{color:'#bf9afa'}}>Freier Flug · {fmt(Math.hypot(...model.at(-1)))} Blöcke</b>
   <b style={{color:'#62e3bc'}}>{measured.length>1?measured.length-1+' Messpunkte':'Keine Folgemessung'}</b>
   {s.replayId&&<button className="link push" onClick={()=>go('replays',s.replayId)}>Replay öffnen →</button>}
  </div>
  <p>{top?'X / Z ab Trefferpunkt':'Weg entlang des Impulses / Höhenänderung'} in Blöcken. Die gestrichelte Kurve nutzt den gesendeten Impuls und nimmt Landung auf Ausgangshöhe an. Reale Positionen enthalten auch Steuerung, Kollisionen und weitere Treffer.</p>
 </div>
}
export default function CombatLab({data,go}){
 const [air,setAir]=useState(false),[speed,setSpeed]=useState(0),[filter,setFilter]=useState('')
 const [trial,simulate]=useState(null)
 const [held,hold]=useState(null),[selected,pick]=useState(null),[outcome,choose]=useState('')
 const c=data.combat
 const paths=[arc(c,false,air,speed),arc(c,true,air,speed)]
 if(trial)paths.push(arc({...c,...trial,verticalLimit:trial.vertical,airHorizontal:null,airVertical:null},true,air,speed))
 const colors=['#bf9afa','#62e3bc','#ffb76d']
 const left=Math.min(0,...paths.flat().map(p=>p[0])),w=Math.max(5,...paths.flat().map(p=>p[0]))-left,h=Math.max(2,...paths.flat().map(p=>p[1]))
 const rows=(held??data.strikes??[]).filter(s=>[s.player,s.target,s.targetName,s.result].join(' ').toLowerCase().includes(filter.toLowerCase())&&(!outcome||(outcome==='yes')===accepted(s)))
 const hits=rows.filter(accepted),impulses=rows.filter(s=>s.velocity)
 const current=rows.find(s=>strikeId(s)===selected)||impulses[0]||rows[0]
 return <div className="trajectories">
 <section className="pane">
  <div className="flex"><h3>Trefferanalyse</h3><span className="cbLive" data-frozen={!!held}>{held?'Standbild':'Live'}</span>
   <button className="btn push" onClick={()=>{hold(held?null:data.strikes||[]);pick(null)}}>{held?'Live fortsetzen':'Verlauf anhalten'}</button>
   <button className="link" onClick={()=>go('anticheat')}>Anti-Cheat →</button></div>
  <div className="trajectoryInputs">
   <input type="search" aria-label="Angriffe durchsuchen" value={filter} placeholder="Spieler oder Ergebnis" onChange={e=>{setFilter(e.target.value);pick(null)}}/>
   <select aria-label="Ergebnis" value={outcome} onChange={e=>{choose(e.target.value);pick(null)}}><option value="">Alle Angriffe</option><option value="yes">Treffer</option><option value="no">Abgelehnt</option></select>
   <strong>{hits.length} / {rows.length} Treffer</strong>
   <strong>{impulses.length} Impulse</strong>
   {selected&&<button className="link" onClick={()=>pick(null)}>Zum neuesten Impuls</button>}
  </div>
  {current?.velocity?<HitPlot strike={current} go={go}/>:current?<p>{current.player} → {target(current)} · {current.result} · Kein Rückstoßimpuls</p>:<p>Keine passenden Angriffe im aktuellen Verlauf.</p>}
 </section>
 <section className="pane"><div className="flex"><h3>Letzte 64 Angriffe</h3><small>Zum Untersuchen eine Zeile auswählen.</small></div>
 <div className="cbRows"><table><thead><tr>{['Laufzeit','Angriff','Ergebnis','Distanz / Reichweite','Ping / Rückblick','Blick X / Y','Schaden','Impuls X / Y / Z'].map(t=><th key={t}>{t}</th>)}</tr></thead>
 <tbody>{rows.map((s,i)=><tr key={i} data-active={s===current} onClick={()=>pick(strikeId(s))}><td>{fmt(s.time/1000,2)} s</td><td><button className="link">{s.player} → {target(s)}</button></td><td style={{color:accepted(s)?'var(--green)':'#ffb76d'}}>{s.result}{s.blocked?' · Block':''}{s.sprint?' · Sprint':''}</td><td>{fmt(s.distance)} / {fmt(s.reach??c.reach)}</td><td>{s.ping} / {s.rewind} ms</td><td>{fmt(s.yaw,0)}° / {fmt(s.pitch,0)}°</td><td>{fmt(s.damage)}</td><td>{s.velocity?.map(n=>fmt(n)).join(' / ')||'–'}</td></tr>)}</tbody></table></div></section>
 <section className="pane"><div className="flex"><h3>Rückstoß · alle Welten und Kits</h3><button className="link push" onClick={()=>go('server')}>Servereinstellungen →</button></div>
 <div className="trajectoryInputs"><label><input type="checkbox" checked={air} onChange={e=>setAir(e.target.checked)}/> In der Luft (−0,12 Y)</label><label>Vorbewegung {fmt(speed)} <input type="range" min="-.4" max=".4" step=".01" value={speed} onChange={e=>setSpeed(+e.target.value)}/></label></div>
 <div className="trajectoryInputs"><label><input type="checkbox" checked={!!trial} onChange={()=>simulate(trial?null:{horizontal:c.horizontal,vertical:c.vertical,sprint:c.sprint})}/> Sprint vergleichen</label>
 {trial&&Object.entries({horizontal:'Horizontal',vertical:'Vertikal',sprint:'Sprintbonus'}).map(([field,label])=><label key={field}>{label} {fmt(trial[field])} <input type="range" min="0" max="2" step=".01" value={trial[field]} onChange={e=>simulate({...trial,[field]:+e.target.value})}/></label>)}</div>
 <svg viewBox="0 0 760 228" role="img" aria-label="Flugbahnen mit und ohne Sprint">
 {[0,1,2,3,4].map(t=><g key={t}><path stroke="#ffffff13" d={'M42 '+(200-t*44)+'H742'}/><text x="0" y={205-t*44}>{fmt(t*h/4,1)}</text><text x={42+t*169} y="222">{fmt(left+t*w/4,1)}</text></g>)}
 {paths.map((path,i)=><polyline key={i} points={path.map(([x,y])=>[42+676*(x-left)/w,200-y*176/h].join(',')).join(' ')} stroke={colors[i]} strokeDasharray={i===2?'6 4':undefined} strokeWidth="3" fill="none"/>)}</svg>
 <div className="trajectoryInputs">{paths.map((p,i)=><strong key={i} style={{color:colors[i]}}>{['Normal','Sprint','Vorschau'][i]} · {fmt(p.at(-1)[0])} Blöcke</strong>)}</div>
 <p>Schätzung für einen geraden Treffer ohne Gegensteuerung, Hindernisse oder Verzauberungen. Die Vorschau verändert keine Serverwerte.</p></section>
 </div>
}
