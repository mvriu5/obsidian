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
function Track({frames}){
  const [step,seek]=useState(null)
  const row=frames[Math.min(step??frames.length-1,frames.length-1)]
  const xs=frames.map(p=>p.x),zs=frames.map(p=>p.z)
  const left=Math.min(...xs),top=Math.min(...zs)
  const width=Math.max(...xs)-left,height=Math.max(...zs)-top
  const scale=Math.min(300/Math.max(.5,width),114/Math.max(.5,height))
  const point=p=>[160+(p.x-left-width/2)*scale,68+(p.z-top-height/2)*scale]
  const [x,y]=point(row)
  return <div className="ox-track">
    <svg viewBox="0 0 320 136" role="img" aria-label="Bewegung von oben">
      <polyline points={frames.map(p=>point(p).join(',')).join(' ')} fill="none" stroke="#ad90fe" strokeWidth="2"/>
      <circle cx={x} cy={y} r={5} fill="#b494ff" stroke="white" strokeWidth={2}/>
      <path d={'M'+x+' '+y+'l0 13'} stroke="white" strokeWidth="2" transform={'rotate('+(row.yaw||0)+' '+x+' '+y+')'}/>
    </svg>
    <input type="range" min={0} max={frames.length-1} aria-label="Bewegungsverlauf" value={step??frames.length-1} onChange={e=>seek(Number(e.target.value))}/>
    <small>XYZ {num(row.x)} / {num(row.y)} / {num(row.z)} · {num(row.hp)} HP</small>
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
          {ev&&<><small>{ev.world} · {ev.ping} ms · {ev.ground?'Am Boden':'In der Luft'} · {ev.corrections} Korrekturen</small>
            {!!ev.frames?.length&&<Track key={current.id} frames={ev.frames}/>}</>}
          {current.replayId&&<button className="link" onClick={()=>go('replays',current.replayId)}>Replay öffnen · {current.replayId}</button>}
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
  </div>
}
const metrics={players:'Spieler',tps:'TPS',cpu:'CPU (%)',ram:'RAM (MiB)',mspt:'Tickdauer (ms)',p95:'P95 (ms)',inKiB:'Eingang (KiB/s)',outKiB:'Ausgang (KiB/s)'}
const mean=(rows,k)=>{
  const values=rows.map(r=>r[k]).filter(Number.isFinite)
  return values.length?values.reduce((a,b)=>a+b,0)/values.length:null
}
export function Comparisons({data}){
  const [span,set]=useState(60),[key,choose]=useState('mspt')
  const samples=data.profiler?.minutes||[],end=samples.at(-1)?.t||0
  const periods=[0,1].map(i=>{
    const finish=end-i*span*60,start=finish-span*60
    const rows=samples.filter(r=>r.t>start&&r.t<=finish)
    return {start,finish,rows,color:i?'#85caff':'var(--accent)',label:i?'Vorher':'Zuletzt'}
  })
  const ceiling=Math.max(.001,...periods.flatMap(p=>p.rows.map(r=>r[key]||0)))
  return <div className="ox">
    <Card title="Zeiträume im Vergleich" icon={BarChart3} tools={<Tabs items={[[15,'15 Min.'],[60,'1 Std.'],[360,'6 Std.'],[720,'12 Std.']]} value={span} change={set}/>}>
      <div className="ox-row">
        <select aria-label="Messwert" value={key} onChange={e=>choose(e.target.value)}>{Object.entries(metrics).map(([k,label])=><option key={k} value={k}>{label}</option>)}</select>
        <small className="ox-push">{data.profiler?.storage?'Verlauf gespeichert':'Verlauf im Arbeitsspeicher'}</small>
      </div>
      {!samples.length?<Empty>Warte auf den ersten Minutenwert …</Empty>:<>
        <div className="ox-row">{periods.map(p=><span key={p.label} style={{color:p.color}}>{p.label} · {stamp(p.start)} – {stamp(p.finish,true)} · {p.rows.length} Werte</span>)}</div>
        <div className="ox-graph">
          <small>{num(ceiling,3)}</small>
          <svg viewBox="0 0 960 192" preserveAspectRatio="none" role="img" aria-label={metrics[key]}>
            {periods.map(p=>{
              const points=p.rows.filter(r=>Number.isFinite(r[key])).map(r=>({x:(r.t-p.start)/(span*60)*950+5,y:188-184*r[key]/ceiling,r}))
              return <g key={p.label} fill={p.color}>
                <path d={points.map(({x,y,r},i)=>(!i||r.t-points[i-1].r.t>90?'M':'L')+x+' '+y).join(' ')} stroke={p.color} strokeWidth="2" fill="none"/>
                {points.map(({x,y,r})=><circle key={r.t} cx={x} cy={y} r={points.length>100?1.8:3}><title>{stamp(r.t)+' · '+num(r[key],3)}</title></circle>)}
              </g>
            })}
          </svg>
          <small>0</small>
        </div>
      </>}
      <small>Jeder Punkt steht für eine gemessene Minute. Die Zeiträume enden mit dem letzten Messwert. Fehlende Minuten fließen nicht in den Mittelwert ein.</small>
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
