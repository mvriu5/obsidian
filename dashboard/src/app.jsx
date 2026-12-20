import React,{useEffect,useRef,useState} from 'react'
import {createRoot} from 'react-dom/client'
import {Activity,ChartNoAxesCombined,Check,ChevronRight,Clock3,Copy,Cpu,Database,FlaskConical,Globe2,LayoutDashboard,MemoryStick,Menu,Radio,Search,Server as Machine,ShieldCheck,SlidersHorizontal,Swords,Terminal,Users,X,ArrowRight,ArrowUpRight,TriangleAlert,Map as MapIcon,Layers} from 'lucide-react'
import './app.css'
import Matches from './Matches'
import Players from './Players'
import Lab from './Lab'
import {Practice,Worlds,Server} from './Server'
import {Head} from './Head'

const pages={
 home:['Übersicht',LayoutDashboard,Overview],matches:['Matches',Swords,Matches],players:['Spieler',Users,Players],
 practice:['Practice',SlidersHorizontal,Practice],worlds:['Welten',Globe2,Worlds],server:['Server',Machine,Server],
 performance:['Performance',ChartNoAxesCombined,Performance],events:['Ereignisse',Terminal,Events],lab:['Practice Lab',FlaskConical,Lab]
}
const series={
 tps:['TPS','',Activity,'#6be4b7',20],mspt:['Tickdauer','ms',Clock3,'#c4a2ff',1],cpu:['CPU','%',Cpu,'#69caff',1],ram:['RAM','MiB',MemoryStick,'#f9b979',1],players:['Spieler','',Users,'#b993ff',1],packets:['Pakete','/s',Radio,'#ff92ab',1]
}
const format=(v,n=1)=>v==null?'–':v.toLocaleString('de-DE',{maximumFractionDigits:n})
const two=n=>String(n).padStart(2,'0')
const duration=s=>[Math.floor(s/3600),Math.floor(s/60)%60,s%60].map(two).join(':')
const time=t=>new Date(t*1000).toLocaleTimeString('de-DE')
function Plot({history,metric,small=false}){
 const [hover,set]=useState(null)
 const [,unit,,,min]=series[metric], color=series[metric][3]
 const data=history.filter(p=>Number.isFinite(p[metric]))
 const w=500,h=small?80:150,high=Math.max(min,...data.map(p=>p[metric]))*1.08
 const id=React.useId()
 const points=data.map((p,i)=>[data.length===1?w:i*w/(data.length-1),h-4-p[metric]/high*(h-8)])
 const line=points.map(([x,y],i)=>(i?'L':'M')+x.toFixed(1)+' '+y.toFixed(1)).join('')
 const i=hover==null?null:Math.round(hover*(data.length-1))
 return <div className={small?'spark':'plot'} onPointerLeave={()=>set(null)} onPointerMove={small?undefined:e=>{const b=e.currentTarget.getBoundingClientRect();set(Math.max(0,Math.min(1,(e.clientX-b.left)/b.width)))}}>
 <svg viewBox={'0 0 '+w+' '+h} preserveAspectRatio="none" role="img" aria-label={series[metric][0]+' im Zeitverlauf'}>
 <defs><linearGradient id={id} x1="0" x2="0" y1="0" y2="1"><stop stopColor={color} stopOpacity=".33"/><stop offset="1" stopColor={color} stopOpacity=".015"/></linearGradient></defs>
 {!small&&[0,.25,.5,.75,1].map(f=><path key={f} d={'M0 '+h*f+'h500'} stroke="#353244" strokeDasharray="4 5"/>)}
 {data.length>1&&<><path d={line+' L500 '+h+'H0Z'} fill={'url(#'+id+')'}/><path d={line} fill="none" stroke={color} vectorEffect="non-scaling-stroke" strokeWidth="2" strokeLinejoin="round"/></>}
 {points[i]&&<path d={'M'+points[i][0]+' 0v'+h} stroke={color} strokeDasharray="3 2"/>}</svg>
 {!small&&data.length<2&&<span className="warm">Messung läuft …</span>}
 {!small&&points[i]&&<span className="readout" style={{left:Math.min(78,Math.max(0,hover*100-12))+'%'}}>{time(data[i].t)} · {format(data[i][metric],2)} {unit}</span>}
 {!small&&data.length>1&&<div className="axis"><span>{time(data[0].t)}</span><span>{time(data.at(-1).t)}</span></div>}
 </div>
}
function Graph({data,metric,window=120}){
 const [name,unit,Icon,color]=series[metric], history=data.history.slice(-window), value=history.at(-1)?.[metric]
 const valid=history.filter(h=>h[metric]!=null)
 return <section className="pane graph" style={{'--tone':color}}>
 <div className="flex"><Icon size={18}/><h3>{name}</h3><span className="push mono">{format(value,2)} {unit}</span></div>
 <Plot history={history} metric={metric}/>
 <div className="flex muted"><span>Ø {format(valid.length?valid.reduce((sum,h)=>sum+h[metric],0)/valid.length:null,2)}</span><span className="push">Max. {format(valid.length?Math.max(...valid.map(h=>h[metric])):null,2)} {unit}</span></div></section>
}
function Performance({data}){
 const [range,set]=useState(120)
 return <><div className="flex range"><span>Serverprozess · {data.history.length} Messpunkte</span><div className="push">{[30,60,120].map(v=><button key={v} className={'btn '+(v===range?'primary':'')} onClick={()=>set(v)}>{v} s</button>)}</div></div>
 <div className="charts">{Object.keys(series).map(k=><Graph key={k} metric={k} data={data} window={range}/>)}</div>
 <p className="muted">CPU bezieht sich auf alle verfügbaren Kerne. TPS und Tickdauer sind Mittelwerte über fünf Sekunden. RAM zeigt nur den Serverprozess.</p></>
}
function Events({data,compact=false,go}){
 const [search,set]=useState('')
 const entries=data.log.filter(e=>e.join(' ').toLowerCase().includes(search.toLowerCase())).reverse()
 return <section className="pane events"><div className="flex"><Terminal size={18}/><h3>Serverereignisse</h3>{compact?<button className="link push" onClick={()=>go('events')}>Alle <ArrowRight size={14}/></button>:<input className="push" aria-label="Ereignisse filtern" placeholder="Filtern …" value={search} onChange={e=>set(e.target.value)}/>}</div>
 {!entries.length&&<p className="muted">Keine passenden Einträge</p>}
 {entries.slice(0,compact?5:100).map(([t,type,msg],i)=><div className="event" key={i}><time>{time(t)}</time><strong>{type}</strong><span>{msg}</span></div>)}</section>
}
function Overview({data,go}){
 const [metric,set]=useState('mspt')
 const metricKeys=['players','tps','cpu','ram']
 const waiting=data.queues.reduce((s,q)=>s+q.waiting,0)
 const directory=new Map(data.players.map(p=>[p.id,p]))
 return <div className="home">
 <div className="tiles">{metricKeys.map(k=>{
 const [title,unit,Icon,color]=series[k]
 return <button className="pane tile" key={k} style={{'--tone':color}} onClick={()=>k==='players'?go('players'):set(k)}>
 <div className="flex"><Icon size={17}/>{title}<ArrowUpRight className="push" size={14}/></div>
 <strong>{format(k==='players'?data.players.length:data.history.at(-1)?.[k],k==='ram'?0:1)} <small>{k==='players'?'/ '+data.maxPlayers:unit}</small></strong>
 <Plot small history={data.history.slice(-45)} metric={k}/></button>})}</div>
 <div className="homegrid">
 <div className="stack">
 <section className="pane duels"><div className="flex"><Swords size={19}/><h3>Live-Matches</h3><span className="pill">{data.matches.length}</span><button className="link push" onClick={()=>go('matches')}>Alle Matches <ArrowRight size={15}/></button></div>
 {data.matches.length===0?<div className="quiet"><img src="/maps/8.png" alt="Arena Sakura"/><div><small>SAKURA</small><h2>Die Arena ist frei</h2><p>{waiting?waiting+' in der Warteschlange':'Zurzeit läuft kein Match.'}</p><button className="btn" onClick={()=>go('matches')}><MapIcon size={15}/> Arenen ansehen</button></div></div>:
 data.matches.slice(0,5).map(m=>{
 const members=m.players.map(id=>directory.get(id)).filter(Boolean)
 return <button key={m.id} className="duel" onClick={()=>go('matches',m.id)}>
 <img src={'/maps/'+(m.mapIndex+1)+'.png'} alt=""/><span><b>{m.map}</b><small>{m.kit} · {m.ranked?'Ranked':'Unranked'}</small></span>
 <span className="versus">{members.slice(0,2).map((p,i)=><React.Fragment key={p.id}>{i>0&&<em>vs</em>}<Head name={p.name}/><span><b>{p.name}</b><small>♥ {format(p.hp,1)} · {p.hits} Treffer</small></span></React.Fragment>)}{members.length>2&&<small>+{members.length-2}</small>}</span>
 <small className="dueltime">{m.phase==='end'?'Ende':m.phase==='countdown'?m.countdown+' …':duration(m.seconds).slice(3)}</small><ChevronRight size={16}/></button>
 })}</section>
 <div className="pane groupchart"><div className="flex"><ChartNoAxesCombined size={18}/><h3>Performance</h3><select className="push" aria-label="Messwert" value={metric} onChange={e=>set(e.target.value)}>{Object.entries(series).map(([k,[v]])=><option key={k} value={k}>{v}</option>)}</select></div><Graph data={data} metric={metric}/></div>
 </div>
 <div className="stack"><section className="pane queue"><div className="flex"><Layers size={18}/><h3>Warteschlangen</h3><span className="pill push">{waiting}</span></div>
 {data.queues.filter(q=>q.waiting).sort((a,b)=>b.waiting-a.waiting).slice(0,5).map(q=><div className="qrow" key={q.kit+q.ranked}>{q.kit} · {q.ranked?'Ranked':'Unranked'}<b>{q.waiting}</b></div>)}
 {!waiting&&<p className="muted">Niemand wartet auf ein Duell.</p>}<button className="link" onClick={()=>go('practice')}>Practice verwalten <ArrowRight size={15}/></button></section>
 <section className="pane roster"><div className="flex"><Users size={18}/><h3>Spieler online</h3><button className="link push" onClick={()=>go('players')}>Alle <ArrowRight size={15}/></button></div>
 {data.players.slice(0,5).map(p=><button key={p.id} onClick={()=>go('players',p.id)} className="person"><Head name={p.name} size={29}/><span>{p.name}<small>{p.world}</small></span><small className="push">{p.ping} ms</small></button>)}
 {!data.players.length&&<p className="muted">Noch keine Spieler verbunden.</p>}</section>
 <Events data={data} compact go={go}/></div>
 </div></div>
}
function route(){
 const [key,id]=location.hash.slice(1).split('/')
 return [Object.hasOwn(pages,key)?key:'home',id?Number(id):undefined]
}
function App(){
 const [[key,focusId],setPage]=useState(route),[data,setData]=useState(null),[offline,setOffline]=useState(false),[toast,setToast]=useState(null),[menu,setMenu]=useState(false)
 const timer=useRef(),generation=useRef(0),busy=useRef(false),[pending,lock]=useState(false)
 const [title,,Page]=pages[key]
 function go(page,id){location.hash=page+(id!=null?'/'+id:'');setMenu(false)}
 useEffect(()=>{
 const change=()=>{setPage(route());window.scrollTo(0,0)}
 window.addEventListener('hashchange',change);return()=>window.removeEventListener('hashchange',change)
 },[])
 function notify(message,error=false){clearTimeout(timer.current);setToast({message,error});timer.current=setTimeout(()=>setToast(null),4300)}
 async function refresh(){
 const ticket=++generation.current
 try{
 const res=await fetch('/api/state',{cache:'no-store',signal:AbortSignal.timeout(5000)})
 if(!res.ok)throw Error()
 const state=await res.json()
 if(ticket===generation.current){setData(state);setOffline(false)}
 return state.matches.length
 }catch{if(ticket===generation.current)setOffline(true)}
 }
 useEffect(()=>{
 let closed=false,t
 async function poll(){const live=await refresh();if(!closed)t=setTimeout(poll,document.hidden?4000:live?450:1050)}
 poll();return()=>{closed=true;clearTimeout(t)}
 },[])
 async function act(action,params={}){
 if(busy.current||offline)return false
 busy.current=true;lock(true)
 try{
 const res=await fetch('/api/action',{method:'POST',headers:{'Content-Type':'application/json','X-Obsidian-Token':data.token},body:JSON.stringify({...params,action}),signal:AbortSignal.timeout(9000)})
 const r=await res.json();if(!r.ok)throw Error(r.error||'Aktion fehlgeschlagen.')
 notify(r.message);await refresh();return true
 }catch(e){notify(e.message,true);return false}finally{busy.current=false;lock(false)}
 }
 if(!data)return <div className="loading"><img src="/icon.png" alt=""/><h2>Obsidian</h2>{offline?'Server nicht erreichbar. Neuer Versuch läuft …':'Verbinde mit dem Server …'}</div>
 const props={data,go,act,focusId}
 return <div className={'shell '+(menu?'nav-open':'')}>
 {menu&&<button className="scrim" aria-label="Menü schließen" onClick={()=>setMenu(false)}/>}
 <aside className="rail">
 <div className="logo"><img src="/icon.png" alt=""/><span>OBSIDIAN<small>Server Dashboard</small></span></div>
 <nav>{Object.entries(pages).map(([k,[label,Icon]])=><React.Fragment key={k}>
 {['home','practice','performance','lab'].includes(k)&&<small>{{home:'Live',practice:'Verwaltung',performance:'System',lab:'Testumgebung'}[k]}</small>}
 <button aria-current={key===k?'page':undefined} onClick={()=>go(k)}><Icon size={18}/>{label}{k==='matches'&&<span>{data.matches.length}</span>}{k==='players'&&<span>{data.players.length}</span>}{k==='lab'&&data.labRunning&&<i className="dot"/>}</button>
 </React.Fragment>)}</nav>
 <div className="railfoot"><ShieldCheck size={16}/> Nur lokal <small>v{data.version}</small></div>
 </aside>
 <main className="workspace">
 <header className="top"><button className="hamb" onClick={()=>setMenu(true)} aria-label="Navigation"><Menu size={21}/></button>
 <div><h1>{title}</h1><span>{data.season||'Obsidian'} · Java 26.4.1</span></div>
 <span className="uptime"><Clock3 size={15}/>{duration(data.uptime)}</span>
 <button className="addr" title="Port kopieren" onClick={()=>navigator.clipboard.writeText(String(data.port)).then(()=>notify('Port kopiert.'),()=>notify('Kopieren fehlgeschlagen.',true))}><Machine size={15}/> Port {data.port}<Copy size={13}/></button>
 <span className={'state '+(offline?'off':'')}><i className="dot"/>{offline?'Getrennt':'Online'}</span></header>
 {offline&&<div className="warning" role="alert">Verbindung unterbrochen. Letzter Stand sichtbar, Aktionen gesperrt.</div>}
 <div className="view" inert={offline||undefined}>
 {key!=='lab'&&<Page key={key} {...props}/>}
 {(key==='lab'||data.labRunning)&&<div hidden={key!=='lab'}><Lab {...props}/></div>}
 </div>
 </main>
 {pending&&!toast&&<div className="toast">Wird ausgeführt …</div>}
 {toast&&<div className={'toast '+(toast.error?'bad':'')} role="status">{toast.error?<TriangleAlert size={18}/>:<Check size={18}/>}{toast.message}<button aria-label="Schließen" onClick={()=>setToast(null)}><X size={15}/></button></div>}
 </div>
}
createRoot(document.getElementById('root')).render(<App/>)
