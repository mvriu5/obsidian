import React,{useEffect,useRef,useState} from 'react'
import {Archive,ArrowRight,Box,ChevronRight,Clock3,FolderOpen,History,Lock,Package,Plus,Puzzle,Save,Search,ShieldCheck,SlidersHorizontal,Swords} from 'lucide-react'
import './Management.css'

const num=(n,d=3)=>Number.isFinite(n)?n.toLocaleString('de-DE',{maximumFractionDigits:d}):'–'
const size=n=>n>=2**30?num(n/2**30,2)+' GiB':n>=2**20?num(n/2**20,2)+' MiB':n>=1024?num(n/1024,1)+' KiB':num(n)+' B'
const admin=data=>data.operations?.role==='admin'

const occupied=data=>!!(data.matches?.length||data.players?.some(p=>p.status==='queue'||p.matchId!=null))
function Guard({data,go,children,requiresIdle}){
  return <div className="mg">
    {!admin(data)&&<aside className="mg-guard"><Lock size={15}/>Zum Bearbeiten brauchst du Adminrechte.<button className="link" onClick={()=>go('roles')}>Rolle ändern <ArrowRight size={14}/></button></aside>}
    {requiresIdle&&occupied(data)&&<aside className="mg-guard"><Clock3 size={15}/>Änderungen sind möglich, sobald alle Matches und Warteschlangen beendet sind.<button className="link" onClick={()=>go('matches')}>Matches <ArrowRight size={14}/></button></aside>}
    {admin(data)&&(data.management?children:<section className="pane muted">Verwaltungsdaten sind gerade nicht verfügbar.</section>)}
  </div>
}

function Confirm({title,label,children,onConfirm,close,disabled,danger=false}){
  const ref=useRef(null)
  const [busy,wait]=useState(false)
  const id=React.useId()
  useEffect(()=>{
    const dialog=ref.current
    dialog.showModal()
    return ()=>dialog.close()
  },[])
  async function submit(){
    wait(true)
    try{if(await onConfirm())close()}finally{wait(false)}
  }
  return <dialog ref={ref} aria-labelledby={id} className="pane mg-confirm" onCancel={e=>{e.preventDefault();if(!busy)close()}}>
    <h3 id={id}>{title}</h3>
    {children}
    {disabled&&<p role="alert">Der Serverstatus hat sich geändert. Prüfe die Auswahl erneut.</p>}
    <footer><button className="btn" disabled={busy} onClick={close}>Abbrechen</button>
    <button className={'btn '+(danger?'danger':'primary')} disabled={busy||disabled} onClick={submit}>{busy?'Bitte warten …':label}</button></footer>
  </dialog>
}

const fields=[
  ['reach','Reichweite',1,6,'Maximale Distanz in Blöcken'],
  ['horizontal','Horizontaler Rückstoß',0,2,'Impuls vom Angreifer weg'],
  ['vertical','Vertikaler Rückstoß',0,2,'Impuls nach oben'],
  ['sprint','Sprintbonus',0,2,'Zusätzlicher Rückstoß beim Sprinten'],
  ['verticalLimit','Höhenlimit',0,2,'Obergrenze für den vertikalen Impuls'],
  ['sprintVertical','Vertikaler Sprintbonus',0,2,'Zusätzlicher Impuls nach oben'],
  ['friction','Reibung',1,10,'Abbau des bisherigen Impulses'],
  ['slowdown','Abbremsung',0,1,'Tempo nach dem Treffer'],
  ['damageScale','Schadensfaktor',0.1,5,'Multiplikator für Treffer'],
  ['criticalMultiplier','Kritische Treffer',1,5,'Schadensmultiplikator'],
  ['sharpness','Schärfe',0,10,'Bonus durch Verzauberung'],
  ['hurtTicks','Trefferschutz',0,100,'Ticks nach einem Treffer']
]
const labels=Object.fromEntries([['pvp','PvP'],['sprintReset','Sprint zurücksetzen'],...fields])
const format=v=>typeof v==='boolean'?(v?'An':'Aus'):weather[v]||num(Number(v),5)
const signature=config=>Object.keys(labels).map(k=>config?.[k]).join('|')

function Reach({live,draft}){
  const pos=n=>28+42*Math.min(6,Math.max(1,n))
  const end=pos(draft),old=pos(live)
  return <div className="mg-map">
    <div className="flex"><span>Reichweite</span><strong className="push">{num(draft)} Blöcke</strong></div>
    <svg viewBox="0 0 310 126" role="img" aria-label={'Aktuell '+num(live)+' Blöcke, Entwurf '+num(draft)}>
      {Array.from({length:6},(_,i)=><g key={i} transform={'translate('+(28+42*i)+' 72)'}>
        <rect width="41" height="22" fill="#30273e"/><rect width="41" height="4" fill="#665483"/>
        <path d="M5 7h6v5H5zM30 14h6v5h-6zM18 10h4v4h-4z" fill="#49395f"/>
        <text x="42" y="39" textAnchor="middle" fill="#aaa0ba" fontSize="11">{i+1}</text>
      </g>)}
      <rect x="28" y="32" width={end-28} height="40" fill="#ba94ff1a"/>
      <path d={'M28 52H'+end} stroke="#b899fc" strokeDasharray="4 3" strokeWidth="2"/>
      <path d={'M'+old+' 22V72'} stroke="#76e7ba" strokeDasharray="3 3" strokeWidth="2"/>
      <path d={'M'+end+' 23V72'} stroke="#c6a9ff" strokeWidth="2"/>
      <path d={'M'+(end-5)+' 21h10l-5 6z'} fill="#c6a9ff"/>
      <path d="M14 30h16v16H14zm2 17h12v14H16zm0 15h5v10h-5zm7 0h5v10h-5z" fill="#d0baff"/>
      <path d="M24 37h6v4h-6z" fill="#35264c"/>
    </svg>
    <small><i/> Entwurf <i/> Live</small>
  </div>
}

function Editor({data,act}){
  const current=data.management.config
  const {revision,pending}=data.management
  const locked=!!pending||!revision||occupied(data)
  const [edit,set]=useState(null)
  const [confirm,ask]=useState(null)
  const base=edit?.base||current
  const values=edit?.values||current
  const change=(key,v)=>set({base,revision:edit?.revision??revision,values:{...values,[key]:v}})
  const stale=signature(base)!==signature(current)||(edit&&edit.revision!==revision)
  const valid=fields.every(([k,,min,max])=>values[k]!==''&&Number(values[k])>=min&&Number(values[k])<=max&&(k!=='hurtTicks'||Number.isInteger(+values[k])))
  const payload=Object.fromEntries(Object.keys(labels).map(k=>[k,typeof values[k]==='boolean'?values[k]:Number(values[k])]))
  const changes=Object.keys(labels).filter(k=>base[k]!==payload[k])
  const rollback=confirm?.action==='rollback'
  return <div className="mg-layout">
    <section className="pane">
      <div className="flex"><SlidersHorizontal size={19}/><h3>Kampfregeln</h3><span className="mg-chip push">Serverweit</span></div>
      <div className="mg-row"><Swords size={19}/><div><b>PvP</b><small>Schaden zwischen Spielern zulassen</small></div>
        <button role="switch" aria-label="PvP" aria-checked={values.pvp} className="mg-switch push" disabled={!admin(data)} onClick={()=>change('pvp',!values.pvp)}><span/></button>
      </div>
      <div className="mg-row"><b>Sprint nach Angriff zurücksetzen</b><button role="switch" aria-label="Sprint zurücksetzen" aria-checked={!!values.sprintReset} className="mg-switch push" onClick={()=>change('sprintReset',!values.sprintReset)}><span/></button></div>
      {fields.map(([k,label,min,max,hint])=><div className="mg-setting" key={k}>
        <label htmlFor={'mg-'+k}>{label}<small>{hint}</small></label>
        <input aria-label={label+' einstellen'} type="range" min={min} max={max} step={k==='hurtTicks'?1:0.01} value={values[k]||min} disabled={!admin(data)} onChange={e=>change(k,e.target.value)}/>
        <input type="number" id={'mg-'+k} min={min} max={max} step="any" disabled={!admin(data)} value={values[k]} onChange={e=>change(k,e.target.value)} onKeyDown={e=>{if(e.key==='Enter')e.preventDefault()}}/>
      </div>)}
      {!valid&&<p className="mg-error" role="alert">Bitte prüfe die Eingaben. Der Trefferschutz muss ganzzahlig sein.</p>}
    </section>
    <aside className="mg-stack mg-saves">
      <Reach live={current.reach} draft={valid?payload.reach:current.reach}/>
      <section className="pane"><div className="flex"><Save size={18}/><h3>Änderungen</h3></div>
        {stale?<p role="alert">Die Konfiguration wurde inzwischen geändert. Lade die aktuellen Werte.</p>:changes.length&&valid?<Diff keys={changes} from={base} to={payload}/>:<p>{valid?'Die angezeigten Werte sind aktiv.':'Prüfe die Eingaben.'}</p>}
        <div className="mg-actions">
          <button className="btn primary" disabled={locked||!changes.length||!valid||stale} onClick={()=>ask({action:'config',revision,base:signature(base)})}>Prüfen <ArrowRight size={15}/></button>
          <button className="btn" disabled={!edit} onClick={()=>set(null)}>{stale?'Neu laden':'Verwerfen'}</button>
        </div>
        <button className="link mg-undo" disabled={locked||!data.management.canRollback} onClick={()=>ask({action:'rollback',revision,base:signature(current)})}><History size={15}/>Vorherige Konfiguration</button>
      </section>
    </aside>
    {confirm&&<Confirm title={rollback?'Konfiguration zurücksetzen?':'Kampfregeln speichern?'} close={()=>ask(null)} label={rollback?'Zurücksetzen':'Speichern'} disabled={locked||confirm.revision!==revision||confirm.base!==signature(current)||(rollback&&!data.management.canRollback)}
      onConfirm={async()=>{if(await act(confirm.action,rollback?{revision}:{...payload,revision})){set(null);return true}}}>
      {rollback?<p>Die vorige Version dieser Serversitzung ersetzt die aktuellen Regeln. Offene Eingaben gehen verloren.</p>:<Diff keys={changes} from={base} to={payload}/>}
      <p>Der Server speichert die Werte dauerhaft und lädt die Plugins neu. {!rollback&&"Kommentare in obsidian.toml können verloren gehen."}</p>
    </Confirm>}
  </div>
}
function Diff({keys,from,to}){
  return <div className="mg-diff">{keys.map(k=><div key={k}>{labels[k]||worldLabels[k]}<span>{format(from[k])}</span><ArrowRight size={13}/><b>{format(to[k])}</b></div>)}</div>
}
const worldLabels={radius:'Weltradius',instancePvp:'PvP in der Instanz',pvp:'PvP in der Welt',hunger:'Hunger',damage:'Schaden',environment_damage:'Umweltschaden',fall_damage:'Fallschaden',natural_regeneration:'Natürliche Heilung',block_breaking:'Blöcke abbauen',block_placing:'Blöcke setzen',item_dropping:'Gegenstände abwerfen',player_collision:'Spielerkollisionen',weather:'Wetter',time:'Tageszeit',daylight_cycle:'Tag-Nacht-Zyklus',physics:'Blockphysik',view_distance:'Sichtweite',viewDistance:'Globale Sichtweite',practice:'Practice aktivieren',lobby:'Practice-Lobby'}
const weather={clear:'Klar',rain:'Regen',thunder:'Gewitter'}
const bounds={radius:[16,29999984,'Blöcke'],view_distance:[0,12,'Chunks · 0 übernimmt den Serverwert'],time:[0,23999,'Ticks · 6.000 ist Mittag'],viewDistance:[2,12,'Chunks']}
function ConfigPanel({data,act,startup=false,current}){
  const {revision,pending}=data.management
  const [draft,set]=useState(null)
  const [dialog,open]=useState(null)
  const values=draft?.values||current
  const base=draft?.base||current
  const keys=Object.keys(worldLabels).filter(k=>Object.hasOwn(values,k))
  const dirty=keys.filter(k=>values[k]!==base[k])
  const stale=draft&&draft.revision!==revision
  const update=(k,v)=>set({base,revision:draft?.revision??revision,values:{...values,[k]:v}})
  const valid=keys.every(k=>!bounds[k]||(Number.isInteger(values[k])&&values[k]>=bounds[k][0]&&values[k]<=bounds[k][1]&&!(k==='view_distance'&&values[k]===1)))
  const failed=!valid||(startup&&values.lobby&&!values.practice)
  const blocked=occupied(data)||!revision||stale||!!pending
  const undo=dialog?.action==='undoStartup'
  return <div className="mg-layout">
    <section className="pane">
      <div className="flex"><SlidersHorizontal size={18}/><h3>{startup?'Beim nächsten Start':current.name}</h3></div>
      {startup?<p>Diese Einstellungen greifen beim nächsten Serverstart. Practice muss für die Lobby aktiviert sein.</p>:<p>PvP erfordert die Freigabe auf Server-, Instanz- und Weltebene sowie aktivierten Schaden.</p>}
      <fieldset disabled={!!pending||!!stale} className="mg-world">
        {keys.map(k=><div key={k} className="mg-row">
          <div><b>{worldLabels[k]}</b>{bounds[k]&&<small>{bounds[k][2]}</small>}</div>
          {bounds[k]?<input aria-label={worldLabels[k]} type="number" className="push" min={bounds[k][0]} max={bounds[k][1]} value={values[k]} onChange={e=>update(k,e.target.value===''?'':Number(e.target.value))}/>:
            k==='weather'?<select className="push" aria-label="Wetter" value={values[k]} onChange={e=>update(k,e.target.value)}>{Object.entries(weather).map(([v,name])=><option key={v} value={v}>{name}</option>)}</select>:
            <button type="button" className="mg-switch push" role="switch" aria-label={worldLabels[k]} aria-checked={!!values[k]} onClick={()=>update(k,!values[k])}><span/></button>}
        </div>)}
      </fieldset>
    </section>
    <aside className="pane mg-saves"><div className="flex"><Save size={18}/><h3>{pending?'Neustart ausstehend':'Änderungen'}</h3></div>
      {stale?<p role="alert">Die Konfiguration wurde geändert. Lade die aktuellen Werte.</p>:failed?<p className="mg-error">Bitte prüfe alle Eingaben. {startup?'Die Lobby benötigt Practice.':'Erlaubt sind 0 oder 2–12 Chunks, 0–23.999 Ticks und 16–29.999.984 Blöcke.'}</p>:dirty.length?<Diff keys={dirty} from={base} to={values}/>:<p>{pending?'Die Startwerte sind vorgemerkt.':'Keine offenen Änderungen.'}</p>}
      <div className="mg-actions">
        {startup&&pending?<button className="btn" disabled={occupied(data)||!revision} onClick={()=>open({action:'undoStartup',revision})}><History size={15}/>Vormerkung aufheben</button>:
        <button className="btn primary" disabled={blocked||failed||!dirty.length} onClick={()=>open({action:startup?'startupConfig':'worldConfig',revision})}>Prüfen <ArrowRight size={14}/></button>}
        {draft&&<button className="btn" onClick={()=>set(null)}>{stale?'Neu laden':'Verwerfen'}</button>}
      </div>
    </aside>
    {dialog&&<Confirm title={undo?'Vormerkung aufheben?':startup?'Startwerte vormerken?':'Regeln für '+current.name+' speichern?'} close={()=>open(null)}
      label={undo?'Aufheben':'Speichern'} disabled={dialog.revision!==revision||occupied(data)} onConfirm={async()=>{if(await act(dialog.action,undo?{revision}:{...values,revision})){set(null);return true}}}>
      {undo?<p>Die bisherigen Startwerte bleiben erhalten.</p>:<Diff keys={dirty} from={base} to={values}/>}
      <p>{startup?'Der laufende Server bleibt unverändert.':'Der Server lädt die Einstellungen und Plugins neu.'} Kommentare in obsidian.toml können verloren gehen.</p>
    </Confirm>}
  </div>
}

export function Configuration(props){
  const {worlds=[],startup,pending,config}=props.data.management||{}
  const [tab,choose]=useState('combat')
  const [world,pick]=useState('')
  const current=worlds.find(w=>w.name===world)||worlds[0]
  return <Guard {...props} requiresIdle>
    <div className="mg-tabs">{[['combat','Kampfregeln'],['world','Welten & Instanzen'],['startup','Serverstart']].map(([key,title])=>
      <button key={key} className={'btn '+(tab===key?'primary':'')} aria-pressed={tab===key} onClick={()=>choose(key)}>{title}</button>)}
      {tab==='world'&&current&&<select className="push" aria-label="Welt auswählen" value={current.name} onChange={e=>pick(e.target.value)}>{worlds.map(w=><option key={w.name}>{w.name}</option>)}</select>}
    </div>
    {pending&&tab!=='startup'&&<aside className="mg-guard">Weitere Änderungen sind nach dem Neustart oder dem Aufheben der Vormerkung möglich.<button className="link" onClick={()=>choose('startup')}>Zum Serverstart</button></aside>}
    {config&&<div hidden={tab!=='combat'}><Editor {...props}/></div>}
    {tab==='world'&&(current?<ConfigPanel key={current.name} {...props} current={current}/>:<section className="pane">Keine verwaltbaren Welten vorhanden.</section>)}
    {startup&&<div hidden={tab!=='startup'}><ConfigPanel startup {...props} current={pending||startup}/></div>}
  </Guard>
}

export function Plugins({data,act,go}){
  const [query,search]=useState('')
  const [filter,choose]=useState('all')
  const [chosen,set]=useState(null)
  const plugins=data.management?.plugins||[]
  const shown=plugins.filter(p=>(filter==='all'||p.enabled===(filter==='on'))&&p.name.toLowerCase().includes(query.trim().toLowerCase()))
  const active=plugins.filter(p=>p.enabled).length
  const metrics=data.profiler?.plugins||[]
  const changed=chosen&&!plugins.some(p=>p.name===chosen.name&&p.enabled===chosen.enabled)
  return <Guard data={data} go={go} requiresIdle>
    <section className="pane">
      <div className="flex"><Puzzle size={19}/><h3>Installierte Plugins</h3><span className="push mg-chip">{active} von {plugins.length} aktiv</span></div>
      <p>Hier verwaltest du WebAssembly-Plugins aus dem Pluginordner. Practice ist im Server integriert.</p>
      {!!plugins.length&&<div className="mg-toolbar">
        <label><Search size={16}/><input aria-label="Plugins durchsuchen" type="search" value={query} onChange={e=>search(e.target.value)} placeholder="Plugin suchen …"/></label>
        <div>{[['all','Alle'],['on','Aktiv'],['off','Inaktiv']].map(([key,title])=><button className="btn" aria-pressed={filter===key} key={key} onClick={()=>choose(key)}>{title}</button>)}</div>
      </div>}
      {shown.map(p=>{
        const metric=metrics.find(m=>m.name===p.name)
        return <article className="mg-row" key={p.name+String(p.enabled)}>
          <div className={'mg-icon '+(p.enabled?'active':'')}><Puzzle size={20}/></div>
          <div><b>{p.name}</b><small>{p.enabled?'Aktiv':'Deaktiviert'}</small></div>
          {p.enabled&&metric&&<div className="mg-cost"><small>{num(metric.mean,4)} ms / Tick</small>
            <meter min={0} max={Math.max(0.001,metric.budget)} value={metric.mean} aria-label="Zeitbudget"/></div>}
          <button className="btn push" disabled={!admin(data)||occupied(data)} onClick={()=>set(p)}>{p.enabled?'Deaktivieren':'Aktivieren'}</button>
        </article>
      })}
      {!shown.length&&<div className="mg-empty"><Package size={32}/><b>{plugins.length?'Keine Treffer':'Keine Plugins installiert'}</b>
        {plugins.length?<button className="link" onClick={()=>{search('');choose('all')}}>Filter löschen</button>:<span>Installierte Erweiterungen erscheinen hier automatisch.</span>}</div>}
      {!!metrics.length&&<button className="link mg-undo" onClick={()=>go('profiler')}>Zeitbudgets ansehen <ArrowRight size={14}/></button>}
    </section>
    {chosen&&<Confirm title={chosen.enabled?'Plugin deaktivieren?':'Plugin aktivieren?'} label={chosen.enabled?'Deaktivieren':'Aktivieren'} danger={chosen.enabled} close={()=>set(null)}
      disabled={!admin(data)||occupied(data)||changed} onConfirm={()=>act('plugin',{name:chosen.name,enabled:!chosen.enabled})}>
      <p><b>{chosen.name}</b></p><p>Die Änderung gilt sofort und bleibt nach dem Neustart erhalten.</p>
    </Confirm>}
  </Guard>
}

function stamp(name){
  const ms=/^obsidian-(\d{13})-/.exec(name)?.[1]
  return ms?new Date(Number(ms)).toLocaleString('de-DE',{dateStyle:'medium',timeStyle:'medium'}):name
}
export function Restore({data,act,go}){
  const [selected,select]=useState(null)
  const [confirm,ask]=useState(null)
  const [query,search]=useState('')
  const {backups=[],restoreStatus}=data.management||{}
  const visible=backups.filter(b=>[stamp(b.name),b.name].join(' ').toLowerCase().includes(query.toLowerCase())).sort((a,b)=>b.name.localeCompare(a.name))
  const chosen=selected?visible.find(b=>b.name===selected):visible[0]
  const current=backups.find(b=>b.name===confirm?.name)
  return <Guard data={data} go={go}>
    <div className="mg-layout">
      <section className="pane">
        <div className="flex"><Archive size={18}/><h3>Sicherungen</h3><span className="mg-chip push">{backups.length}</span></div>
        {!!backups.length&&<div className="mg-toolbar"><label><Search size={16}/><input type="search" placeholder="Datum oder Kennung …" aria-label="Sicherungen suchen" value={query} onChange={e=>{search(e.target.value);select(null)}}/></label></div>}
        <div className="mg-files">{visible.map(b=><button key={b.name} className="mg-row" aria-pressed={chosen===b} onClick={()=>select(b.name)}>
          <div className="mg-icon"><Archive size={18}/></div>
          <div><b>{stamp(b.name)}</b><small>{num(b.files)} Dateien · {size(b.bytes)}</small></div>
          <ChevronRight className="push" size={16}/>
        </button>)}</div>
        {!visible.length&&<div className="mg-empty"><Archive size={32}/><b>{backups.length?'Keine Treffer':'Keine Sicherungen verfügbar'}</b></div>}
        <div className="mg-actions"><button className="btn" disabled={!admin(data)} onClick={()=>act('backup')}><Plus size={16}/>Sicherung erstellen</button>
          <button className="link" onClick={()=>go('storage')}>Speicher <ArrowRight size={14}/></button></div>
      </section>
      <aside className="mg-stack">
        <section className="pane mg-restore">
          <div className="flex"><ShieldCheck size={18}/><h3>Offline-Kopie</h3></div>
          <p>Der Server kopiert die Sicherung in einen neuen Ordner. Die laufende Welt und die Spielerdaten bleiben unverändert.</p>
          {chosen&&<><code>{chosen.name}</code><p>{num(chosen.files)} Dateien · {size(chosen.bytes)}</p>
          <button className="btn primary" disabled={!admin(data)} onClick={()=>ask(chosen)}><FolderOpen size={16}/>Kopie vorbereiten</button></>}
        </section>
        {restoreStatus&&<section className="pane" role="status"><div className="flex"><Clock3 size={17}/><h3>Wiederherstellung</h3></div><p>{restoreStatus}</p></section>}
      </aside>
    </div>
    {confirm&&<Confirm title="Sicherung wiederherstellen?" label="Kopie erstellen" close={()=>ask(null)}
      disabled={!admin(data)||!current||current.bytes!==confirm.bytes||current.files!==confirm.files} onConfirm={()=>act('restoreBackup',{name:confirm.name})}>
      <p>{stamp(confirm.name)} · {size(confirm.bytes)}</p><code>{confirm.name}</code>
      <p>Für die Kopie wird zusätzlicher Speicherplatz benötigt. Der Server bleibt online.</p>
    </Confirm>}
  </Guard>
}

const itemLabel=name=>name.replaceAll('_',' ')
let itemList
export function SlotEditor({player,slot,stack,act,close}){
  const [inventory,load]=useState(itemList)
  const [failed,setError]=useState(false)
  const [retry,again]=useState(0)
  const [previous]=useState(()=>({previousItem:stack?.item||'',previousCount:stack?.count||0}))
  const [item,choose]=useState(previous.previousItem)
  const [count,amount]=useState(previous.previousCount||1)
  const [query,search]=useState('')
  const [confirm,ask]=useState(null)
  const stale=(stack?.item||'')!==previous.previousItem||(stack?.count||0)!==previous.previousCount
  useEffect(()=>{
    if(itemList){load(itemList);return}
    const abort=new AbortController()
    setError(false)
    fetch('/api/items',{headers:{'X-Obsidian-Session':sessionStorage.getItem('obsidian-session')||''},signal:AbortSignal.any([abort.signal,AbortSignal.timeout(6000)])})
      .then(r=>{if(!r.ok)throw Error();return r.json()})
      .then(rows=>{
        if(!Array.isArray(rows)||!rows.length)throw Error()
        if(!abort.signal.aborted){itemList=rows;load(rows)}
      }).catch(()=>{if(!abort.signal.aborted)setError(true)})
    return ()=>abort.abort()
  },[retry])
  if(stale)return <section className="mg-edit"><small role="alert">Dieser Platz hat sich geändert. Wähle ihn erneut aus.</small><button className="btn" onClick={close}>Schließen</button></section>
  if(failed)return <section className="mg-edit"><small>Gegenstände konnten nicht geladen werden.</small><button className="btn" onClick={()=>again(retry+1)}>Erneut versuchen</button></section>
  if(!inventory)return <section className="mg-edit muted">Gegenstände laden …</section>
  const max=inventory.find(i=>i.name===item)?.max||0
  const canSave=Number.isInteger(+count)&&+count>=1&&+count<=max&&(item!==previous.previousItem||+count!==previous.previousCount)
  const list=inventory.filter(i=>i.max>0&&i.name.includes(query.toLowerCase().trim().replaceAll(' ','_'))).slice(0,60)
  return <section className="mg-edit" aria-label="Platz bearbeiten">
    <strong><Box size={15}/>Platz {slot} · {slot>=36?'Schnellzugriff':'Rucksack'}</strong>
    <input type="search" placeholder="Gegenstand suchen …" aria-label="Gegenstand suchen" value={query} onChange={e=>search(e.target.value)}/>
    <div>{list.length?list.map(i=><button type="button" aria-pressed={i.name===item} key={i.name} onClick={()=>{choose(i.name);amount(Math.min(i.max,+count||1))}}>{itemLabel(i.name)}</button>):<small>Keine Treffer</small>}</div>
    {!!item&&<label>{itemLabel(item)}<input type="number" aria-label="Anzahl" min="1" max={max} step="1" value={count} onChange={e=>amount(e.target.value)}/><small>/ {max}</small></label>}
    <footer><button className="btn primary" disabled={!canSave} onClick={()=>ask({item,count:+count})}>Übernehmen</button>
    {stack&&<button className="btn danger" onClick={()=>ask({item:'',count:0})}>Leeren</button>}
    <button className="btn" onClick={close}>Abbrechen</button></footer>
    {confirm&&<Confirm title={confirm.item?'Platz ändern?':'Platz leeren?'} label={confirm.item?'Speichern':'Leeren'} danger={!confirm.item} close={()=>ask(null)}
      disabled={!player.editable||stale}
      onConfirm={async()=>{if(await act('inventory',{id:player.id,slot,...previous,...confirm})){close();return true}}}>
      <p>{player.name} · Platz {slot}</p>
      <p>{stack?itemLabel(stack.item)+' × '+stack.count:'Leer'} → {confirm.item?itemLabel(confirm.item)+' × '+confirm.count:'Leer'}</p>
      {stack&&stack.item!==confirm.item&&<p>Der bisherige Stapel samt Verzauberungen und Namen geht verloren.</p>}
    </Confirm>}
  </section>
}
