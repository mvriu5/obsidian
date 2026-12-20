import React,{useState} from 'react'
import './CombatLab.css'

// Free flight over level terrain. Input velocities are in blocks per tick.
export function arc(c,sprint,air,speed){
 let vx=speed/(c.friction||2)+((air?c.airHorizontal:null)??c.horizontal)+(sprint?c.sprint:0)
 let vy=Math.min((air?-.12:0)/(c.frictionY||2)+((air?c.airVertical:null)??c.vertical),c.verticalLimit??c.vertical)+(sprint?c.sprintVertical??.1:0)
 let x=0,y=air?1:0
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
export default function CombatLab({data,go}){
 const [air,setAir]=useState(false),[speed,setSpeed]=useState(0),[filter,setFilter]=useState('')
 const [trial,simulate]=useState(null)
 const c=data.combat
 const paths=[arc(c,false,air,speed),arc(c,true,air,speed)]
 if(trial)paths.push(arc({...c,...trial,verticalLimit:trial.vertical,airHorizontal:null,airVertical:null},true,air,speed))
 const colors=['#bf9afa','#62e3bc','#ffb76d']
 const left=Math.min(0,...paths.flat().map(p=>p[0])),w=Math.max(5,...paths.flat().map(p=>p[0]))-left,h=Math.max(2,...paths.flat().map(p=>p[1]))
 const rows=(data.strikes||[]).filter(s=>[s.player,s.target,s.result].join(' ').toLowerCase().includes(filter.toLowerCase()))
 return <div className="trajectories">
 <section className="pane"><div className="flex"><h3>Rückstoß · alle Welten und Kits</h3><button className="link push" onClick={()=>go('server')}>Servereinstellungen →</button></div>
 <div className="trajectoryInputs"><label><input type="checkbox" checked={air} onChange={e=>setAir(e.target.checked)}/> In der Luft (−0,12 Y)</label><label>Vorbewegung {fmt(speed)} <input type="range" min="-.4" max=".4" step=".01" value={speed} onChange={e=>setSpeed(+e.target.value)}/></label></div>
 <div className="trajectoryInputs"><label><input type="checkbox" checked={!!trial} onChange={()=>simulate(trial?null:{horizontal:c.horizontal,vertical:c.vertical,sprint:c.sprint})}/> Sprint vergleichen</label>
 {trial&&Object.entries({horizontal:'Horizontal',vertical:'Vertikal',sprint:'Sprintbonus'}).map(([field,label])=><label key={field}>{label} {fmt(trial[field])} <input type="range" min="0" max="2" step=".01" value={trial[field]} onChange={e=>simulate({...trial,[field]:+e.target.value})}/></label>)}</div>
 <svg viewBox="0 0 760 228" role="img" aria-label="Flugbahnen mit und ohne Sprint">
 {[0,1,2,3,4].map(t=><g key={t}><path stroke="#ffffff13" d={'M42 '+(200-t*44)+'H742'}/><text x="0" y={205-t*44}>{fmt(t*h/4,1)}</text><text x={42+t*169} y="222">{fmt(left+t*w/4,1)}</text></g>)}
 {paths.map((path,i)=><polyline key={i} points={path.map(([x,y])=>[42+676*(x-left)/w,200-y*176/h].join(',')).join(' ')} stroke={colors[i]} strokeDasharray={i===2?'6 4':undefined} strokeWidth="3" fill="none"/>)}</svg>
 <div className="trajectoryInputs">{paths.map((p,i)=><strong key={i} style={{color:colors[i]}}>{['Normal','Sprint','Vorschau'][i]} · {fmt(p.at(-1)[0])} Blöcke</strong>)}</div>
 <p>Schätzung für einen geraden Treffer ohne Gegensteuerung, Hindernisse oder Verzauberungen. Die Vorschau verändert keine Serverwerte.</p></section>
 <section className="pane"><div className="flex"><h3>Letzte 64 Angriffe</h3><input className="push" value={filter} placeholder="Spieler oder Ergebnis" onChange={e=>setFilter(e.target.value)}/></div>
 <div style={{overflowX:'auto'}}><table><thead><tr>{['Laufzeit','Angriff','Ergebnis','Distanz','Ping / Rückblick','Blick X / Y','Schaden','Impuls X / Y / Z'].map(t=><th key={t}>{t}</th>)}</tr></thead>
 <tbody>{rows.map((s,i)=><tr key={i}><td>{fmt(s.time/1000,1)} s</td><td>{s.player} → #{s.target}</td><td>{s.result}{s.blocked?' · Block':''}{s.sprint?' · Sprint':''}</td><td>{fmt(s.distance)}</td><td>{s.ping} / {s.rewind} ms</td><td>{fmt(s.yaw,0)}° / {fmt(s.pitch,0)}°</td><td>{fmt(s.damage)}</td><td>{s.velocity?.map(n=>fmt(n)).join(' / ')||'–'}</td></tr>)}</tbody></table></div>
 {!rows.length&&<p>Keine passenden Angriffe im aktuellen Verlauf.</p>}</section></div>
}
