import React,{useState} from 'react'
import {ArrowUpRight, ChevronLeft, ChevronRight, Radio, Map, Clock3} from 'lucide-react'
import {Head} from './Head'

export function Spotlight({data,go,directory,duration}){
 const [chosen,select]=useState(null)
 const list=data.matches
 const index=Math.max(0,list.findIndex(m=>m.id===chosen))
 const match=list[index]
 const members=match?.players.map(id=>directory.get(id)).filter(Boolean)??[]
 const page=delta=>select(list[(index+delta+list.length)%list.length].id)
 return <section className="spot" aria-label="Arena">
  <div className="atlas" aria-hidden="true">
   <div className="rings"/>
   <img key={match?.mapIndex} src={'/maps/'+((match?.mapIndex??7)+1)+'.png'} alt=""/>
  </div>
  <div className="feature">
   <div className="overline">{match?<><Radio size={16}/> {match.phase==='end'?'Rundenende':match.phase==='countdown'?'Countdown':'Live-Match'} <i/> {match.kit} <i/> {match.ranked?'Ranked':'Unranked'}</>:<><Map size={16}/> Arena im Fokus</>}</div>
   <h2>{match?.map??'Sakura'}</h2>
   {match?<div className="contest">{members.slice(0,2).map((p,i)=><React.Fragment key={p.id}>{i>0&&<em>vs</em>}<button onClick={()=>go('players',p.id)}><Head name={p.name} size={26}/>{p.name}</button></React.Fragment>)}{members.length>2&&<small>+{members.length-2}</small>}</div>:<p>Momentan läuft kein Match.</p>}
   <div className="featureNav">
    <button className="btn primary" onClick={()=>go('matches',match?.id)}>{match?'Match ansehen':'Matches öffnen'} <ArrowUpRight size={17}/></button>
    {match&&<span className="flex mono"><Clock3 size={15}/>{duration(match.seconds).replace(/^00:/,'')}</span>}
   </div>
  </div>
  {list.length>1&&<div className="pager">
   <button aria-label="Vorheriges Match" onClick={()=>page(-1)}><ChevronLeft size={17}/></button>
   <span>{String(index+1).padStart(2,'0')} <em>/ {String(list.length).padStart(2,'0')}</em></span>
   <button aria-label="Nächstes Match" onClick={()=>page(1)}><ChevronRight size={17}/></button>
  </div>}
 </section>
}
