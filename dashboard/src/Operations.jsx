import React,{useEffect,useRef,useState} from 'react'
import {Activity,Archive,ArrowDown,ArrowRight,BarChart3,CalendarClock,Check,CircleAlert,Clock3,Database,Download,Eye,Flag,Folder,HardDrive,KeyRound,Lock,LogOut,Pause,Play,RefreshCw,Search,Send,ShieldCheck,Terminal,Timer,Users} from 'lucide-react'
import {Head} from './Head'
import './Operations.css'

const num=(n,dec=2)=>Number.isFinite(n)?n.toLocaleString('de-DE',{maximumFractionDigits:dec}):'–'
const bytes=n=>n==null?'–':n>=1073741824?num(n/1073741824)+' GiB':n>=1048576?num(n/1048576)+' MiB':num(n/1024,1)+' KiB'
const stamp=(t,short=false)=>t?new Date(t*1000).toLocaleString('de-DE',short?{hour:'2-digit',minute:'2-digit',second:'2-digit'}:{day:'2-digit',month:'2-digit',hour:'2-digit',minute:'2-digit'}):'–'
const duration=s=>[s>=86400&&Math.floor(s/86400)+' T',s>=3600&&Math.floor(s/3600)%24+' Std.',s>=60&&Math.floor(s/60)%60+' Min.',s<3600&&Math.floor(s%60)+' s'].filter(Boolean).join(' ')
const who=data=>data.operations?.role||'viewer'
const roles={viewer:'Beobachter',moderator:'Moderator',admin:'Administrator'}
const upper=s=>s.charAt(0).toUpperCase()+s.slice(1)
function Card({icon:Icon,title,children,tools,className=''}) {
  return <section className={'pane ox-card '+className}>
    <div className="flex"><Icon size={18}/><h3>{title}</h3>{tools&&<div className="ox-tools">{tools}</div>}</div>{children}
  </section>
}
function Empty({children}){return <div className="ox-empty">{children}</div>}
function Stat({name,value,detail,tone}){return <div className="pane ox-stat"><small>{name}</small><strong style={{color:tone}}>{value}</strong>{detail&&<small>{detail}</small>}</div>}
function Guard({data,go,mod=false}){
  if(who(data)==='admin'||(mod&&who(data)==='moderator'))return null
  return <div className="ox-banner"><Lock size={15}/>Zum Bearbeiten brauchst du {mod?'Moderationsrechte':'Adminrechte'}.<button className="link" onClick={()=>go('roles')}>Rolle ändern <ArrowRight size={14}/></button></div>
}
function Tabs({items,value,change}){return <div className="ox-tabs">{items.map(([id,label])=><button type="button" key={id} aria-pressed={id===value} onClick={()=>change(id)}>{label}</button>)}</div>}
function useAsk(){
  const ref=useRef(null)
  const [dialog,set]=useState(null)
  function ask(title,body,run,danger=false){
    set({title,body,run,danger})
    ref.current.showModal()
  }
  return [ask,<dialog ref={ref} className="ox-dialog" aria-label="Bestätigung">
    <h3>{dialog?.title}?</h3><p>{dialog?.body}</p>
    <div className="ox-row"><button autoFocus className="btn" onClick={()=>ref.current.close()}>Abbrechen</button>
    <button className={'btn '+(dialog?.danger?'danger':'primary')} onClick={()=>{ref.current.close();dialog.run()}}>{dialog?.title}</button></div>
  </dialog>]
}

const commands={help:'Verfügbare Befehle',list:'Spieler auflisten',stats:'Aktuelle Tickrate',performance:'Leistung auswerten',plugins:'Geladene Plugins',worlds:'Welten auflisten',version:'Serverversion',save:'Spielstand speichern',backup:'Sicherung anlegen',reload:'Einstellungen neu laden',say:'An alle schreiben',kick:'Spieler trennen'}
export function Console({data,act,go}){
  const [ask,modal]=useAsk(),area=useRef(null),field=useRef(null),history=useRef([]),cursor=useRef(-1)
  const [filter,search]=useState(''),[input,set]=useState(''),[paused,pause]=useState(null),[level,choose]=useState('')
  const [follow,stick]=useState(true),read=who(data)!=='admin'
  const logs=paused||data.log||[],levels=[...new Set(logs.map(row=>row[1]))]
  useEffect(()=>{if(read){pause(null);set('');history.current=[];cursor.current=-1}},[read])
  const entries=logs.filter(([t,type,msg])=>(!level||level===type)&&[stamp(t,true),type,msg].join(' ').toLowerCase().includes(filter.toLowerCase()))
  useEffect(()=>{if(follow&&area.current)area.current.scrollTop=area.current.scrollHeight},[logs,follow,filter,level])
  if(who(data)==='viewer')return <div className="ox"><Guard data={data} go={go} mod/><Empty>Das Serverprotokoll ist für Beobachter ausgeblendet.</Empty></div>
  const suggestions=input.startsWith('kick ')?data.players.filter(p=>p.name.toLowerCase().startsWith(input.slice(5).toLowerCase())).map(p=>['kick '+p.name,p.world]):
    Object.entries(commands).filter(([cmd])=>cmd.startsWith(input.toLowerCase()))
  const complete=cmd=>{set(cmd+(['kick','say'].includes(cmd)?' ':''));field.current.focus()}
  function key(e){
    if(e.key==='Tab'&&suggestions.length&&input&&input!==suggestions[0][0]&&!e.shiftKey){e.preventDefault();complete(suggestions[0][0])}
    if(e.key==='ArrowUp'||e.key==='ArrowDown'){
      e.preventDefault()
      cursor.current=Math.max(-1,Math.min(history.current.length-1,cursor.current+(e.key==='ArrowUp'?1:-1)))
      set(history.current[cursor.current]||'')
    }
  }
  const text=input.trim(),[verb,...args]=text.split(/\s+/)
  const valid=Object.hasOwn(commands,verb)&&(verb==='say'?args.length>0:verb==='kick'?args.length===1:!args.length)
  function submit(e){
    e.preventDefault()
    if(!valid||read)return
    async function run(){
      if(await act('console',{text})){
        history.current=[text,...history.current.filter(v=>v!==text)].slice(0,40)
        cursor.current=-1;set('');pause(null);stick(true);search('');choose('')
      }
    }
    if(['reload','backup','say','kick'].includes(verb))ask('Befehl ausführen',text,run,verb==='kick')
    else run()
  }
  function download(){
    const a=document.createElement('a')
    a.href=URL.createObjectURL(new Blob([entries.map(([t,k,s])=>stamp(t)+' ['+k+'] '+s).join('\n')],{type:'text/plain;charset=utf-8'}))
    a.download='obsidian-konsole.txt';a.click();setTimeout(()=>URL.revokeObjectURL(a.href),1000)
  }
  return <div className="ox">
    <Guard data={data} go={go}/>
    <Card title="Serverkonsole" icon={Terminal} tools={<>
      <button className="btn" onClick={()=>{pause(paused?null:logs);stick(!!paused)}}>{paused?<Play size={14}/>:<Pause size={14}/>}{paused?'Fortsetzen':'Anzeige pausieren'}</button>
      <button className="btn" onClick={download} disabled={!entries.length}><Download size={15}/>Export</button>
    </>}>
      <div className="ox-row"><label className="ox-search"><Search size={16}/><input aria-label="Log durchsuchen" type="search" value={filter} placeholder="Im Protokoll suchen …" onChange={e=>search(e.target.value)}/></label>
        <select aria-label="Kategorie" value={level} onChange={e=>choose(e.target.value)}><option value="">Alle Kategorien</option>{[...new Set([...levels,...(level?[level]:[])])].map(k=><option key={k}>{k}</option>)}</select>
        <button className={'btn '+(follow?'primary':'')} aria-pressed={follow} onClick={()=>stick(!follow)}><ArrowDown size={14}/>Folgen</button>
      </div>
      <div className="ox-terminal" ref={area} onScroll={e=>{const a=e.currentTarget;if(a.scrollHeight-a.scrollTop-a.clientHeight>32)stick(false)}}>
        {!entries.length&&<Empty>Keine passenden Einträge</Empty>}
        {entries.map(([t,type,msg],i)=><div key={i}><time>{stamp(t,true)}</time><strong style={{color:/error|warn|ban|stop/i.test(type)?'var(--red)':/join|start|ready/i.test(type)?'var(--green)':'var(--accent)'}}>{type}</strong><span>{msg}</span></div>)}
      </div>
      {!read&&<><form onSubmit={submit} className="ox-row">
        <input ref={field} className="ox-input" aria-label="Konsolenbefehl" value={input} spellCheck={false} autoComplete="off" maxLength={260} placeholder="Befehl eingeben · Tab ergänzt · ↑ Verlauf" onChange={e=>{set(e.target.value);cursor.current=-1}} onKeyDown={key}/>
        <button className="btn primary" disabled={!valid}><Send size={14}/>Ausführen</button>
      </form>
      <div className="ox-row">{suggestions.slice(0,12).map(([cmd,label])=><button key={cmd} title={label} className="ox-chip" onClick={()=>complete(cmd)}>{cmd}</button>)}
        {!suggestions.length&&!valid&&<small>{verb==='say'?'Schreibe hinter say deine Nachricht.':'Kein passender Befehl.'}</small>}</div></>}
    </Card>{modal}
  </div>
}

export function Roles({data,act}){
  const [key,set]=useState(''),role=who(data),locked=data.operations?.locked
  async function login(e){
    e.preventDefault()
    const value=key;set('')
    await act('login',{key:value})
  }
  return <div className="ox">
    <Card title="Deine Sitzung" icon={KeyRound} tools={<span className="ox-chip">{roles[role]}</span>}>
      {locked?<form className="ox-row" onSubmit={login}>
        <input aria-label="Rollenschlüssel" className="ox-input" required type="password" autoComplete="off" placeholder="Rollenschlüssel eingeben" value={key} onChange={e=>set(e.target.value)}/>
        <button className="btn primary" disabled={!key}>Anmelden</button>
        {role!=='viewer'&&<button type="button" className="btn" onClick={()=>{set('');act('logout')}}><LogOut size={15}/>Abmelden</button>}
      </form>:<p>Lokaler Betrieb ohne Schlüssel. Jede Person mit Zugriff auf dieses Dashboard kann den Server verwalten.</p>}
    </Card>
    <div className="ox-three">{[
      ['viewer',Eye,'Dashboard und Leistungsdaten lesen.'],
      ['moderator',ShieldCheck,'Meldungen prüfen, Spieler moderieren und Matches beenden.'],
      ['admin',KeyRound,'Zusätzlich Server, Konsole, Sicherungen und Zeitpläne verwalten.']
    ].map(([k,Icon,detail])=><Card key={k} icon={Icon} title={roles[k]} className={role===k?'ox-focus':''} tools={role===k?<Check size={18}/>:null}><p>{detail}</p></Card>)}</div>
    <Card title="Zugriff einrichten" icon={Lock}><p>Setze vor dem Serverstart <code>OBSIDIAN_DASHBOARD_ADMIN_KEY</code> für die Administration und optional <code>OBSIDIAN_DASHBOARD_MOD_KEY</code> für Moderatoren. Verwende unterschiedliche, geheime Schlüssel mit mindestens 16 Zeichen. Bei aktivem Schutz starten neue Sitzungen als Beobachter.</p><small>Die Webrollen vergeben keine Operatorrechte im Spiel.</small></Card>
  </div>
}

const jobs={save:['Speichern',Database,15],backup:['Backup erstellen',Archive,180],restart:['Neu starten',RefreshCw,1440]}
function Schedule({kind,task,ask,act,disabled}){
  const [label,Icon,preset]=jobs[kind], [value,set]=useState(null)
  const minutes=task?.minutes||0, interval=value??(minutes||preset)
  function change(n){
    ask(n?'Zeitplan übernehmen':'Zeitplan deaktivieren',label+(n?' alle '+duration(n*60)+'.':' wird nicht mehr automatisch ausgeführt.'),async()=>{if(await act('task',{kind,minutes:n}))set(null)})
  }
  return <Card icon={Icon} title={label} tools={<span className="ox-chip">{minutes?'Aktiv':'Aus'}</span>}>
    <p>{minutes?'Alle '+duration(minutes*60)+' · '+(task.remaining?'in '+duration(task.remaining):'fällig'):'Kein Intervall eingerichtet'}</p>
    <form className="ox-stack" onSubmit={e=>{e.preventDefault();change(Number(interval))}}>
      <label>Intervall in Minuten<input type="number" value={interval} required min={1} max={10080} disabled={disabled} onChange={e=>set(e.target.value)}/></label>
      <div className="ox-row"><button className="btn primary" disabled={disabled||Number(interval)===minutes}>{minutes?'Ändern':'Aktivieren'}</button>
      {minutes>0&&<button type="button" className="btn" disabled={disabled} onClick={()=>change(0)}>Deaktivieren</button>}</div>
    </form>
    {task?.last&&<small>Zuletzt · {task.last}</small>}
  </Card>
}
export function Tasks({data,act,go}){
  const [ask,modal]=useAsk(),{tasks=[],supervised}=data.operations||{}, read=who(data)!=='admin'
  const active=data.matches.length||data.queues.some(q=>q.waiting)
  return <div className="ox">
    <Guard data={data} go={go}/>
    <div className="ox-three">{Object.keys(jobs).map(kind=><Schedule key={kind} kind={kind} task={tasks.find(t=>t.kind===kind)} ask={ask} act={act} disabled={read||(kind==='restart'&&!supervised)}/>)}</div>
    <Card icon={CalendarClock} title="Neustart" tools={<span className="ox-chip">{supervised?'Start.cmd aktiv':'Ohne Start.cmd'}</span>}>
      <p>{!supervised?'Starte Obsidian über Start.cmd, um Neustarts zu ermöglichen.':active?'Beende zuerst alle Matches und Warteschlangen.':'Geplante Neustarts warten, bis niemand mehr spielt. Ein manueller Neustart trennt alle verbundenen Spieler.'}</p>
      <div className="ox-row"><button className="btn danger" disabled={read||!supervised||!!active} onClick={()=>ask('Jetzt neu starten','Alle Verbindungen werden getrennt. Das Dashboard ist während des Neustarts kurz nicht erreichbar.',()=>act('restart'),true)}><RefreshCw size={15}/>Jetzt neu starten</button></div>
    </Card>{modal}
  </div>
}
export function Storage({data,act,go}){
  const [ask,modal]=useAsk(),info=data.operations?.storage,read=who(data)!=='admin'
  if(!info)return <Empty>Speicherübersicht wird geladen …</Empty>
  const rows=[['Practice-Datenbank',Database,info.databaseBytes],['Moderation',ShieldCheck,info.moderationBytes],['Replays',Archive,info.replayBytes],['Performance-Verlauf',Activity,info.metricBytes],['Weltdaten gesamt',Folder,info.worldBytes],['Sicherungen',Archive,info.backupsBytes]]
  const max=Math.max(1,...rows.map(r=>r[2]||0))
  return <div className="ox">
    <Guard data={data} go={go}/>
    {info.error&&<div className="ox-banner"><CircleAlert size={16}/>{info.error}</div>}
    <div className="ox-stats">{[['Profile',info.profiles],['Gespeicherte Matches',info.games],['Saisons',info.seasons],['Backups',info.backups]].map(([k,n])=><Stat key={k} name={k} value={num(n)}/>)}</div>
    <div className="ox-two">
      <Card title="Speicherbelegung" icon={HardDrive} tools={<small>Stand {stamp(info.updated,true)}</small>}>
        {rows.map(([name,Icon,value],i)=><div key={name}><div className="ox-row"><Icon size={16}/>{name}<b className="ox-push">{bytes(value)}</b></div><div className="ox-meter"><i style={{width:100*(value||0)/max+'%',background:['var(--accent)','#85caff','var(--green)'][i]}}/></div></div>)}
        <small>Die Weltdaten enthalten Practice, Moderation und Replays. Balken relativ zum größten Eintrag. Aktualisierung ungefähr alle 30 Sekunden.</small>
      </Card>
      <Card title="Sichern" icon={Archive}>
        <p>Speichern aktualisiert den Spielstand. Ein Backup legt eine separate Kopie an und benötigt zusätzlichen Speicherplatz.</p>
        <div className="ox-row"><button className="btn" disabled={read} onClick={()=>act('save')}>Speichern</button>
          <button className="btn primary" disabled={read} onClick={()=>ask('Backup erstellen','Die Sicherung kann die Tickrate vorübergehend senken.',()=>act('backup'))}>Backup erstellen</button></div>
        <button className="link" onClick={()=>go('tasks')}>Zeitpläne verwalten <ArrowRight size={14}/></button>
      </Card>
    </div>{modal}
  </div>
}
const kinds={flag:'Auffälligkeit',report:'Meldung',mute:'Stummschaltung',ban:'Sperre',revoke:'Aufhebung',review:'Prüfung'}
const reviews={open:'Offen',confirmed:'Bestätigt',dismissed:'Verworfen'}
function LinkQuality({ev}){
  const signals=[['Ping',ev.ping,ev.ping>=350],['Jitter',ev.jitterMs,ev.jitterMs>=100],['Tickabstand',ev.tickGapMs,ev.tickGapMs>200],['Wartedauer',ev.queueMs,ev.queueMs>=200]]
  const warnings=signals.filter(s=>s[2]).map(s=>s[0])
  return <div className="ox-stack">
    <div className="ox-signal">{signals.map(([label,value,alert])=><div key={label} data-alert={alert}><small>{label}</small><b>{num(value,0)} ms</b></div>)}</div>
    {(warnings.length>0||ev.lagGrace)&&<div className="ox-banner">
      <CircleAlert size={16}/>{ev.lagGrace?'Lag-Schutz aktiv. ':''}{warnings.length?'Erhöht bei '+warnings.join(', ')+'. ':''}Paketverzögerungen können die Messung verfälschen.
    </div>}
    <small>{ev.world} · {ev.ground==null?'Bodenstatus unbekannt':ev.ground?'Am Boden':'In der Luft'} · {num(ev.corrections)} Korrekturen · {num(ev.cps)} CPS · {num(ev.moveRate)} Bewegungen/s</small>
  </div>
}
function Track({ev}){
  const frames=ev.frames,last=frames.length-1
  const [step,seek]=useState(last),[playing,play]=useState(false),[rate,speed]=useState(1)
  const index=Math.min(step,last),row=frames[index],strikes=ev.strikes||[]
  const eventTime=ev.eventMs??frames[last].t
  const at=t=>frames.reduce((best,p,i)=>Math.abs(p.t-t)<Math.abs(frames[best].t-t)?i:best,0)
  const nearest=at(eventTime),hits=strikes.filter(s=>at(s.time)===index&&s.targetPos)
  const xz=pos=>({x:pos[0],z:pos[2]})
  const points=[...frames,...strikes.flatMap(s=>[s.origin,s.targetPos].filter(Boolean).map(xz))]
  const xs=points.map(p=>p.x),zs=points.map(p=>p.z)
  const left=Math.min(...xs),top=Math.min(...zs)
  const width=Math.max(...xs)-left,height=Math.max(...zs)-top
  const scale=Math.min(300/Math.max(.5,width),114/Math.max(.5,height))
  const point=p=>[160+(p.x-left-width/2)*scale,68+(p.z-top-height/2)*scale]
  const [x,y]=point(row)
  const jump=i=>{play(false);seek(i)}
  useEffect(()=>{
    if(!playing)return
    if(index>=last){play(false);return}
    const timer=setTimeout(()=>seek(index+1),Math.max(10,frames[index+1].t-row.t)/rate)
    return ()=>clearTimeout(timer)
  },[playing,index,rate,last,row.t,frames[index+1]?.t])
  return <div className="ox-track">
    <div className="ox-row"><b>Beweisclip</b><small>{num((frames[last].t-frames[0].t)/1000,1)} s · {frames.length} Bilder</small>
      <button className="ox-chip ox-push" onClick={()=>jump(nearest)}>Zum Hinweis</button></div>
    <svg viewBox="0 0 320 136" role="img" aria-label="Bewegung von oben">
      <polyline points={frames.map(p=>point(p).join(',')).join(' ')} fill="none" stroke="#64577b" strokeWidth="2"/>
      <polyline points={frames.slice(0,index+1).map(p=>point(p).join(',')).join(' ')} fill="none" stroke="#ad90fe" strokeWidth="3"/>
      <circle cx={point(frames[nearest])[0]} cy={point(frames[nearest])[1]} r="8" fill="none" stroke="#ffbf70" strokeWidth="2"/>
      {hits.map((hit,i)=>{
        const [ax,ay]=point(hit.origin?xz(hit.origin):row),[bx,by]=point(xz(hit.targetPos))
        return <g key={i}><line x1={ax} y1={ay} x2={bx} y2={by} stroke="#ff9388" strokeWidth="2" strokeDasharray="4 2"/>
          <circle cx={ax} cy={ay} r="4" fill="#62e3bc"/><circle cx={bx} cy={by} r="7" strokeWidth="2" stroke="#ff9388" fill="none"/></g>
      })}
      <circle cx={x} cy={y} r={5} fill="#b494ff" stroke="white" strokeWidth={2}/>
      <path d={'M'+x+' '+y+'l0 13'} stroke="white" strokeWidth="2" transform={'rotate('+(row.yaw||0)+' '+x+' '+y+')'}/>
    </svg>
    <input type="range" min={0} max={last} aria-label="Bewegungsverlauf" value={index} onChange={e=>jump(Number(e.target.value))}/>
    <div className="ox-row"><button className="ox-chip" disabled={!index} aria-label="Ein Bild zurück" onClick={()=>jump(index-1)}>‹</button>
      <button className="ox-chip" disabled={!last} onClick={()=>{if(index===last)seek(0);play(!playing)}}>{playing?'Pause':'Abspielen'}</button>
      <button className="ox-chip" disabled={index===last} aria-label="Ein Bild vor" onClick={()=>jump(index+1)}>›</button>
      <select aria-label="Clip-Geschwindigkeit" value={rate} onChange={e=>speed(Number(e.target.value))}>{[.25,.5,1,2].map(n=><option key={n} value={n}>{n}×</option>)}</select>
      <b className="ox-push">{num(row.t-eventTime,0)} ms</b></div>
    <small>XYZ {num(row.x)} / {num(row.y)} / {num(row.z)} · {num(row.hp)} HP · {num(row.ping??ev.ping,0)} ms · Blick {num(row.yaw,1)}° / {num(row.pitch,1)}°</small>
    <small>Gold = Hinweis · Weiß = Blickrichtung · Grün = Angreifer · Rot = Ziel</small>
    {!!strikes.length&&<div className="ox-list ox-hits">{strikes.map((s,i)=><button key={i} aria-pressed={at(s.time)===index} onClick={()=>jump(at(s.time))}>
      <b>{num(s.time-eventTime)} ms</b><span>{s.player} → {s.targetName||'#'+s.target}<small>{s.result} · {num(s.damage)} Schaden</small></span>
      <small className="ox-push">{num(s.distance)} / {num(s.reach)} Blöcke</small>
    </button>)}</div>}
  </div>
}
function Penalty({p,ask,act}) {
  const [reason,set]=useState(''),[minutes,when]=useState(15),[kind,type]=useState('tempMute')
  return <form className="ox-stack" onSubmit={e=>{
    e.preventDefault()
    ask(kind==='tempMute'?'Stummschalten':'Sperren',p.name+' · '+duration(minutes*60)+' · '+reason.trim(),async()=>{if(await act(kind,{id:p.id,reason:reason.trim(),minutes:Number(minutes)}))set('')},true)
  }}>
    <div className="ox-row"><select value={kind} aria-label="Maßnahme" onChange={e=>type(e.target.value)}><option value="tempMute">Stummschaltung</option><option value="tempBan">Sperre</option></select>
    <label className="ox-input">Minuten<input type="number" required min={1} max={43200} value={minutes} onChange={e=>when(e.target.value)}/></label></div>
    <input placeholder="Begründung" aria-label="Begründung" required maxLength={160} value={reason} onChange={e=>set(e.target.value)}/>
    <button className="btn danger" disabled={!reason.trim()}>Maßnahme prüfen</button>
  </form>
}
export function AntiCheat({data,act,go}){
  const [ask,modal]=useAsk(),[tab,pick]=useState('open'),[search,set]=useState(''),[id,select]=useState(null),[target,setTarget]=useState('')
  const {history=[],active=[],open=0,staff=[],levels=[]}=data.moderation||{}
  const [past,archive]=useState([]),[status,mark]=useState('')
  async function older(){
    mark('Lade …')
    try{
      const before=past.at(-1)?.id??history.slice(0,64).at(-1)?.id
      const res=await fetch('/api/cases?before='+before,{cache:'no-store',headers:{'X-Obsidian-Session':sessionStorage.getItem('obsidian-session')||''}})
      if(!res.ok)throw Error()
      const rows=await res.json()
      archive(prev=>prev.concat(rows));mark(rows.length<40?'Ende des Verlaufs':'')
    }catch{mark('Laden fehlgeschlagen')}
  }
  const read=who(data)==='viewer'
  if(read)return <div className="ox"><Guard data={data} go={go} mod/><Empty>Fälle und Maßnahmen sind für Beobachter ausgeblendet.</Empty></div>
  const entries=(tab==='active'?active:tab==='all'?[...history,...past.filter(e=>!history.some(h=>h.id===e.id))]:history).filter(e=>(tab!=='open'||e.review==='open')&&[e.name,e.check,e.reason,e.actor].join(' ').toLowerCase().includes(search.toLowerCase())).sort((a,b)=>b.id-a.id)
  const current=entries.find(e=>e.id===id)||entries[0],ev=current?.evidence
  const player=data.players.find(p=>p.id===Number(target))
  return <div className="ox">
    <Guard data={data} go={go} mod/>
    <div className="ox-stats">
      <Stat name="Zur Prüfung" value={open} tone={open?'#ffcd7a':'var(--green)'}/>
      <Stat name="Sperren" value={active.filter(e=>e.kind==='ban').length}/>
      <Stat name="Stummgeschaltet" value={active.filter(e=>e.kind==='mute').length}/>
      <Stat name="Im Staff-Modus" value={staff.length}/>
    </div>
    <div className="ox-two">
      <div className="ox-stack">{levels.length>0&&<Card title="Hinweise je Spieler · 15 Min." icon={Activity}><div className="ox-list">{levels.map((x,i)=><button key={i} onClick={()=>set(x.name)}><b>{x.name}</b> {x.check}<strong className="ox-push">VL {x.level}</strong></button>)}</div></Card>}
      <Card title="Prüfliste" icon={Flag}>
        <Tabs value={tab} change={k=>{pick(k);select(null)}} items={[['open','Offen'],['active','Maßnahmen'],['all','Verlauf']]}/>
        <label className="ox-search"><Search size={16}/><input aria-label="Fälle durchsuchen" type="search" value={search} onChange={e=>set(e.target.value)} placeholder="Spieler oder Grund …"/></label>
        <div className="ox-list">
          {entries.map(e=><button key={e.id} aria-pressed={e.id===current?.id} onClick={()=>select(e.id)}>
            <Head name={e.name} size={30}/><span><b>{e.name}</b><small>{e.check||kinds[e.kind]||e.kind}</small></span><small className="ox-push">{e.at?stamp(e.at):'Bis '+stamp(e.until)}</small>
          </button>)}
          {!entries.length&&<Empty>{tab==='open'&&!search?'Keine offenen Fälle.':'Keine passenden Einträge.'}</Empty>}
        </div>
        {tab==='all'&&history.length>0&&<button className="link" disabled={status==='Lade …'||status==='Ende des Verlaufs'} onClick={older}>{status||'Ältere Fälle laden'}</button>}
        <small>Automatische Hinweise erfordern eine manuelle Prüfung und lösen keine Strafe aus.</small>
      </Card></div>
      <div className="ox-stack">
        {current&&<Card title={'Fall #'+current.id+' · '+current.name} icon={ShieldCheck} tools={<small>{reviews[current.review]||kinds[current.kind]}</small>}>
          <p>{current.reason||current.check||'Kein Grund hinterlegt.'}</p>
          <small>{current.actor||'Server'} · {current.at?stamp(current.at):'Aktiv'}{current.until>0?' · Bis '+stamp(current.until):''}</small>
          {ev&&<><LinkQuality ev={ev}/>
            {!!ev.frames?.length&&<Track key={current.id} ev={ev}/>}</>}
          {current.replayId&&<button className="link" onClick={()=>go('replays',current.replayId+(ev?.replayTick!=null?'?tick='+Math.max(0,ev.replayTick-40):''))}>
            {ev?.replayTick!=null?'Match vor dem Hinweis ansehen':'Replay öffnen'} · {current.replayId}</button>}
          {current.review==='open'&&<div className="ox-row">{['dismissed','confirmed'].map(status=>{
            const label=status==='confirmed'?'Hinweis bestätigen':'Verwerfen'
            return <button key={status} className="btn" disabled={read} onClick={()=>ask(label,'Fall #'+current.id+' · '+current.name+'. Es wird keine automatische Strafe verhängt.',()=>act('reviewFlag',{id:current.id,status}))}>{label}</button>
          })}</div>}
          {tab==='active'&&<button className="btn" disabled={read} onClick={()=>ask('Maßnahme aufheben',current.name+' · '+current.reason,()=>act('revokePenalty',{id:current.id}))}>Maßnahme aufheben</button>}
          {data.players.some(p=>p.name===current.name)&&<button className="link" onClick={()=>setTarget(String(data.players.find(p=>p.name===current.name).id))}>Zur Moderation auswählen <ArrowRight size={14}/></button>}
        </Card>}
        <Card title="Moderation" icon={Users}>
          <select aria-label="Spieler moderieren" value={player?target:''} disabled={!data.players.length} onChange={e=>setTarget(e.target.value)}>
            <option value="">{data.players.length?'Spieler auswählen':'Niemand online'}</option>
            {data.players.map(p=><option key={p.id} value={p.id}>{p.name}</option>)}
          </select>
          {player&&<><button className="link" onClick={()=>go('players',player.id)}>{player.name} öffnen <ArrowRight size={14}/></button>
            {player.admin&&!read&&<button className="btn" onClick={()=>ask('Staff-Modus ändern',player.name,()=>act('staffMode',{id:player.id,enabled:!staff.includes(player.id)}))}>Staff-Modus {staff.includes(player.id)?'beenden':'aktivieren'}</button>}
            {!read&&<Penalty key={player.id} p={player} ask={ask} act={act}/>}</>}
        </Card>
      </div>
    </div>{modal}
  </div>
}


function parseStacks(text){
  const node=name=>({name,total:0,children:new Map()})
  const root=node('CPU')
  let count=0
  for(const line of text.split(/\r?\n/)){
    if(!line.trim()||line.startsWith('#'))continue
    const hit=line.trim().match(/^(.+) ([0-9]+)$/)
    if(!hit||!Number.isSafeInteger(+hit[2]))throw Error('Erwartet werden gefaltete Stacks mit ganzzahliger Anzahl.')
    const frames=hit[1].split(';')
    if(frames.length>256)throw Error('Mehr als 256 Ebenen pro Stack.')
    let parent=root
    parent.total+=+hit[2]
    for(const frame of frames){
      if(!parent.children.has(frame)){
        if(++count>50000)throw Error('Zu viele verschiedene Aufrufpfade.')
        parent.children.set(frame,node(frame))
      }
      parent=parent.children.get(frame)
      parent.total+=+hit[2]
    }
  }
  if(!root.total||!Number.isSafeInteger(root.total))throw Error('Keine gültigen CPU-Samples.')
  return root
}
function Flames(){
  const [path,focus]=useState([]),[error,fail]=useState('')
  const root=path.at(-1),bars=[]
  async function load(e){
    const file=e.target.files[0]
    if(!file)return
    e.target.value=''
    try{
      if(file.size>8*1024*1024)throw Error('Maximal 8 MiB je Profil.')
      focus([parseStacks(await file.text())]);fail('')
    }catch(err){fail(err.message);focus([])}
  }
  function visit(node,x,depth){
    const width=node.total/root.total*100
    if(width<.2||bars.length>=4000)return
    const title=node.name+' · '+num(node.total)+' Samples · '+num(width)+' %'
    bars.push(<button key={bars.length} title={title} aria-label={title} onClick={()=>focus([...path,node])}
      disabled={node===root} style={{width:width+'%',left:x+'%',bottom:depth*23,background:'hsl('+(12+(depth*13+node.name.length*3)%38)+' 85% 70%)'}}>{node.name}</button>)
    for(const child of node.children.values()){
      visit(child,x,depth+1)
      x+=child.total/root.total*100
    }
  }
  if(root)visit(root,0,0)
  return <Card icon={Activity} title="CPU-Flamegraph" tools={<label className="btn">Profil öffnen<input hidden type="file" onChange={load}/></label>}>
    <small>Importiere CPU-Stichproben im Folded-Stack-Format, z. B. aus perf. Die Datei bleibt im Browser. Die Breite zeigt den Anteil an den Samples.</small>
    {error&&<div className="ox-banner">{error}</div>}
    {root&&<>
      <div className="ox-row"><button className="btn" disabled={path.length<2} onClick={()=>focus(path.slice(0,-1))}>Zurück</button><b>{root.name}</b> · {num(root.total)} Samples</div>
      <div className="ox-flames"><div style={{height:Math.max(...bars.map(b=>b.props.style.bottom))+23}}>{bars}</div></div>
      <small>Klicke auf eine Funktion, um in den Aufrufpfad zu zoomen. Bis zu 4.000 Balken ab 0,2 % Breite.</small>
    </>}
  </Card>
}
function Diagnostics({profile}){
  const [tab,set]=useState('recent')
  const {recent=[],plugins=[],memory={},packets=[]}=profile
  const max=Math.max(1,...Object.values(memory))
  const names={Simulation:'simulation::tick',Practice:'practice::tick',Features:'features::tick',HUD:'hud::tick',Dashboard:'dashboard::tick','Anti-Cheat':'watch::review',Chunks:'poll_budget + batch',Plugins:'plugins.event'}
  const [headers,rows]={
    recent:[['Tick','Langsamster Abschnitt','Dauer (ms)','Tick (ms)'],[...recent].reverse().map(([id,name,dt,total])=>['#'+id,names[name]||name,num(dt,4),num(total,4)])],
    packets:[['Richtung','Play-ID','Pakete/s','KiB/s'],packets.map(p=>[p.incoming?'Eingang':'Ausgang',p.id<0?'Sonstige':'0x'+p.id.toString(16).padStart(2,'0'),num(p.pps),num(p.kib)])],
    plugins:[['Plugin','Aufrufe','Ø ms/Tick','Max. (ms)','Budget (ms)','Überschreitungen'],plugins.map(p=>[p.name,p.calls,num(p.mean,4),num(p.peak,4),num(p.budget,3),p.overruns])]
  }[tab]
  return <>
    <Card icon={Timer} title="Messdetails" tools={<Tabs items={[['recent','Ticks'],['packets','Pakettypen'],['plugins','Pluginbudgets']]} value={tab} change={set}/>}>
      {rows.length?<div className="ox-table"><table><thead><tr>{headers.map(k=><th key={k}>{k}</th>)}</tr></thead>
      <tbody>{rows.map((row,i)=><tr key={i}>{row.map((v,j)=><td key={j}>{v}</td>)}</tr>)}</tbody></table></div>:<Empty>Keine Messwerte im aktuellen Zeitraum.</Empty>}
      <small>{tab==='recent'?'Jeweils längster instrumentierter Abschnitt der letzten 40 Ticks. Eingaben liegen außerhalb des Ticks.':tab==='plugins'?'Das Zeitbudget gilt für alle Aufrufe eines Plugins pro Tick. Überschreitungen lösen eine Warnung aus.':'Nach Datenmenge sortiert. Die Play-ID gilt je Richtung.'}</small>
    </Card>
    <Card icon={HardDrive} title="Speicher nach Subsystem">
      {Object.entries(memory).sort((a,b)=>b[1]-a[1]).map(([k,v])=><div key={k}><div className="ox-row">{k}<b className="ox-push">{bytes(v)}</b></div><div className="ox-meter"><i style={{width:v/max*100+'%'}}/></div></div>)}
      <small>Untergrenzen für erfasste Strukturen und Puffer. Gemeinsame Caches und weitere Heap-Daten fehlen. Eine Wachstumswarnung ist ein Hinweis auf ein mögliches Speicherleck.</small>
    </Card>
    <Flames/>
  </>
}
function Connections({data,go}){
  const net=data.network
  if(!net)return null
  const names=new Map((data.players||[]).map(p=>[p.id,p.name]))
  const links=[...(net.connections||[])].sort((a,b)=>b.backlog-a.backlog||b.jitter-a.jitter||a.id-b.id)
  const quality={poor:'Schwach',fair:'Mittel',good:'Gut',excellent:'Sehr gut',pending:'Messung läuft'}
  const total=net.cacheHits+net.cacheMisses
  return <Card icon={Activity} title="Verbindungen" tools={<small>Login · {net.waiting} warten · {net.grace} s Rückkehrpriorität</small>}>
    {links.length?<div className="ox-table" style={{maxHeight:340,overflow:'auto'}}><table>
      <thead><tr>{['Spieler','Qualität','Ping','Jitter','Wartende Pakete','Schreibzeit · max.','Upload','Download'].map(label=><th key={label}>{label}</th>)}</tr></thead>
      <tbody>{links.map(l=><tr key={l.id}>
        <td>{names.has(l.id)?<button className="link" onClick={()=>go('players',l.id)}>{names.get(l.id)}</button>:'#'+l.id}</td>
        <td style={{color:l.quality==='poor'?'var(--red)':undefined}}>{quality[l.quality]}</td>
        <td>{l.ping==null?'–':l.ping+' ms'}</td><td>{l.ping==null?'–':l.jitter+' ms'}</td>
        <td>{l.backlog}</td><td>{l.writeMs} ms</td><td>{num(l.upBps/1024,1)} KiB/s</td><td>{num(l.downBps/1024,1)} KiB/s</td>
      </tr>)}</tbody>
    </table></div>:<Empty>Keine aktiven Verbindungen.</Empty>}
    <small>Aus Spielersicht · Größter Rückstau zuerst{total>0?' · Paketcache '+num(net.cacheHits*100/total,1)+' % Treffer':''}</small>
  </Card>
}

export function Profiler({data,go}){
  const [mode,pick]=useState('players'),[sort,change]=useState('ms')
  const profile=data.profiler||{}, {tick={},stages=[],network={},alerts=[],growthMiB}=profile
  const max=Math.max(.001,...stages.map(s=>s.ms)),rows=[...(profile[mode]||[])].sort((a,b)=>b[sort]-a[sort])
  const cols=[['ms','Zeit · ms'],['memoryKiB','Speicher · KiB'],['inPps','Pakete ↓/s'],['outPps','Pakete ↑/s'],['inKiB','KiB ↓/s'],['outKiB','KiB ↑/s']]
  return <div className="ox">
    {alerts.map((a,i)=><div key={i} className="ox-banner"><CircleAlert size={16}/>{a.message}</div>)}
    <div className="ox-stats">
      <Stat name="Mittlere Tickdauer" value={num(tick.mean,3)+' ms'} detail={num(tick.count)+' Ticks'}/>
      <Stat name="95. Perzentil" value={num(tick.p95,3)+' ms'} detail="Tickdauer"/>
      <Stat name="Längster Tick" value={num(tick.peak,3)+' ms'} tone={tick.peak>50?'var(--red)':undefined}/>
      <Stat name="RAM-Veränderung" value={(growthMiB>0?'+':'')+num(growthMiB)+' MiB'} detail="Letzte 60 Sekunden"/>
    </div>
    <div className="ox-two">
      <Card icon={Timer} title="Zeit pro Phase">
        {stages.map(s=><div key={s.name}><div className="ox-row"><b>{upper(s.name)}</b><span className="ox-push">{num(s.ms,3)} ms</span><small>Max. {num(s.peak,3)}</small></div><div className="ox-meter"><i style={{width:s.ms/max*100+'%'}}/></div></div>)}
        <small>Mittlere Dauer pro Tick. Eingaben werden separat gemessen, mit Spitzenwert pro Ereignis.</small>
      </Card>
      <Card icon={Activity} title="Netzwerk">
        {[['in','Eingang'],['out','Ausgang']].map(([key,label])=><Stat key={key} name={label} value={num(network[key+'KiB'])+' KiB/s'} detail={num(network[key+'Pps'])+' Pakete pro Sekunde'}/>)}
        <small>Spieldaten vor Kompression und Verschlüsselung</small>
        <button className="link" onClick={()=>go('comparisons')}>Zeiträume vergleichen <ArrowRight size={14}/></button>
      </Card>
    </div>
    <Card icon={Users} title="Ressourcenverbrauch" tools={<Tabs items={[['players','Spieler'],['arenas','Arenen']]} value={mode} change={pick}/>}>
      {rows.length?<div className="ox-table"><table><thead><tr><th>{mode==='players'?'Spieler':'Arena'}</th>{cols.map(([k,label])=><th key={k}><button onClick={()=>change(k)}>{label}{k===sort?' ↓':''}</button></th>)}</tr></thead>
        <tbody>{rows.map(row=><tr key={row.id}><td>{mode==='players'?<button className="link" onClick={()=>go('players',row.id)}>{row.name}</button>:row.map+' #'+row.id}</td>
          {cols.map(([k])=><td key={k}>{num(row[k],k==='ms'?4:2)}</td>)}</tr>)}</tbody></table></div>:<Empty>Keine aktiven {mode==='players'?'Spieler':'Arenen'}.</Empty>}
      <small>Zeit für Eingaben, Spieler und Chunks pro Tick. Speicherwerte erfassen nur die gemessenen Strukturen und sind Untergrenzen.</small>
    </Card>
    <Connections data={data} go={go}/>
    <Diagnostics profile={profile}/>
  </div>
}
const metrics={players:'Spieler',tps:'TPS',cpu:'CPU (%)',ram:'RAM (MiB)',mspt:'Tickdauer (ms)',p95:'P95 (ms)',inKiB:'Eingang (KiB/s)',outKiB:'Ausgang (KiB/s)'}
const mean=(rows,k)=>{
  let weight=0,total=0
  for(const row of rows)if(Number.isFinite(row[k])){
    const n=row.counts?.[k]??1
    weight+=n;total+=row[k]*n
  }
  return weight?total/weight:null
}
export function Comparisons({data}){
  const [span,set]=useState(60),[key,choose]=useState('mspt')
  const daily=span>=1440, samples=(daily?data.profiler?.days:data.profiler?.minutes)||[],end=samples.at(-1)?.t||0
  const label=t=>daily?new Date(t*1000).toLocaleDateString('de-DE',{timeZone:'UTC'}):stamp(t)
  const periods=[0,1].map(i=>{
    const finish=end-i*span*60,start=finish-span*60
    const rows=samples.filter(r=>r.t>start&&r.t<=finish)
    return {start,finish,rows,color:i?'#85caff':'var(--accent)',label:i?'Vorher':'Zuletzt'}
  })
  const ceiling=Math.max(.001,...periods.flatMap(p=>p.rows.map(r=>r[key]||0)))
  return <div className="ox">
    <Card title="Zeiträume im Vergleich" icon={BarChart3} tools={<Tabs items={[[15,'15 Min.'],[60,'1 Std.'],[360,'6 Std.'],[720,'12 Std.'],[10080,'7 Tage'],[43200,'30 Tage']]} value={span} change={set}/>}>
      <div className="ox-row">
        <select aria-label="Messwert" value={key} onChange={e=>choose(e.target.value)}>{Object.entries(metrics).map(([k,label])=><option key={k} value={k}>{label}</option>)}</select>
        <small className="ox-push">{data.profiler?.storage?'Verlauf gespeichert':'Verlauf im Arbeitsspeicher'}</small>
      </div>
      {!samples.length?<Empty>Warte auf den ersten Minutenwert …</Empty>:<>
        <div className="ox-row">{periods.map(p=><span key={p.label} style={{color:p.color}}>{p.label} · {label(p.start+(daily?86400:0))} – {label(p.finish)} · {p.rows.length} Werte</span>)}</div>
        <div className="ox-graph">
          <small>{num(ceiling,3)}</small>
          <svg viewBox="0 0 960 192" preserveAspectRatio="none" role="img" aria-label={metrics[key]}>
            {periods.map(p=>{
              const points=p.rows.filter(r=>Number.isFinite(r[key])).map(r=>({x:(r.t-p.start)/(span*60)*950+5,y:188-184*r[key]/ceiling,r}))
              return <g key={p.label} fill={p.color}>
                <path d={points.map(({x,y,r},i)=>(!i||r.t-points[i-1].r.t>(daily?86400:90)?'M':'L')+x+' '+y).join(' ')} stroke={p.color} strokeWidth="2" fill="none"/>
                {points.map(({x,y,r})=><circle key={r.t} cx={x} cy={y} r={points.length>100?1.8:3}><title>{label(r.t)+' · '+num(r[key],3)}</title></circle>)}
              </g>
            })}
          </svg>
          <small>0</small>
        </div>
      </>}
      <small>{daily?'Jeder Punkt zeigt einen UTC-Tag. Mittelwerte sind nach gemessenen Minuten gewichtet. Der letzte Tag kann unvollständig sein.':'Jeder Punkt steht für eine gemessene Minute.'} Die Zeiträume enden mit dem letzten Messwert. Fehlende Minuten fließen nicht in den Mittelwert ein.</small>
    </Card>
    <Card title="Mittelwerte" icon={Clock3}>
      <div className="ox-table"><table><thead><tr><th>Messwert</th><th>Zuletzt</th><th>Vorher</th><th>Differenz</th></tr></thead>
      <tbody>{Object.entries(metrics).map(([k,label])=>{
        const [now,prev]=periods.map(p=>mean(p.rows,k)),diff=now!=null&&prev!=null?now-prev:null
        return <tr key={k}><td><button className="link" onClick={()=>choose(k)}>{label}</button></td><td>{num(now,3)}</td><td>{num(prev,3)}</td><td>{diff>0?'+':''}{num(diff,3)}</td></tr>
      })}</tbody></table></div>
    </Card>
  </div>
}
