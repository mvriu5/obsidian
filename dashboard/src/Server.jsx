import {WorldStudio} from './WorldStudio'
import React, {useMemo, useRef, useState} from 'react'
import {
  Archive, ArrowRight, Blocks, BowArrow, Box, CircleStop, Crosshair,
  Database, Flame, Globe2, Hammer, Heart, Layers, Lock, Megaphone, Moon, Plus,
  Puzzle, RefreshCw, Save, Search, Send, Settings2, Shield, SlidersHorizontal,
  Soup, Sparkles, Swords, Trophy, Users, X
} from 'lucide-react'
import './Server.css'

const format = new Intl.NumberFormat('de-DE').format
function duration(seconds) {
  const mins=Math.floor(seconds/60)
  if (!mins) return Math.floor(seconds)+' s'
  return [mins>=1440 && Math.floor(mins/1440)+' T',mins>=60 && Math.floor(mins/60)%24+' Std.',mins%60+' Min.'].filter(Boolean).join(' ')
}

function Panel({title,icon:Icon,action,children,tone=''}) {
  return <section className={'ops-panel '+tone}>
    <header><Icon size={18}/><h3>{title}</h3>{action}</header>
    {children}
  </section>
}

// Keep confirmations local to the originating page. A native dialog provides
// focus trapping and Escape handling even if a snapshot rerenders the page.
function useOperation(act) {
  const dialog=useRef(null)
  const lock=useRef(false)
  const [prompt,setPrompt]=useState(null)
  const [busy,setBusy]=useState(false)
  async function perform(task) {
    if(lock.current) return
    lock.current=true
    setBusy(true)
    try {
      if(await act(task.key,task.args)) task.after?.()
    } finally {
      lock.current=false
      setBusy(false)
    }
  }
  function ask(key,args,label,note,after) {
    if(lock.current) return
    setPrompt({key,args,label,note,after})
    dialog.current.showModal()
  }
  const modal=<dialog ref={dialog} className="ops-dialog" aria-label="Aktion bestätigen">
    <h3>{prompt?.label}?</h3>
    <p>{prompt?.note}</p>
    <footer><button className="btn" autoFocus onClick={()=>dialog.current.close()}>Abbrechen</button>
      <button className={'btn '+(['stop','seasonNext'].includes(prompt?.key)?'danger':'primary')}
        disabled={busy} onClick={()=>{dialog.current.close();perform(prompt)}}>{prompt?.label}</button></footer>
  </dialog>
  return {ask,perform,busy,modal}
}

export function Server({data,act,go}) {
  const {ask,perform,busy,modal}=useOperation(act)
  const [message,setMessage]=useState('')
  const count=Array.from(message).length
  const blocked=data.matches.length>0 || data.queues.some(q=>q.waiting>0)
  const commands=[
    [Save,'Speichern','Spieler und Welten sichern',()=>perform({key:'save'})],
    [Archive,'Backup erstellen','Separate Sicherung anlegen',()=>ask('backup',{},'Backup erstellen','Die Sicherung benötigt zusätzlichen Speicherplatz. Während des Schreibens kann die Tickrate kurz sinken.')],
    [RefreshCw,'Neu laden',blocked?'Beende zuerst Matches und Warteschlangen.':'Konfiguration und Plugins einlesen',()=>ask('reload',{},'Neu laden','Die gespeicherte Konfiguration ersetzt die laufenden Einstellungen. Temporäre Kampfwerte gehen verloren.'),blocked]
  ]
  const metrics=[
    ['Spieler',data.players.length+' / '+data.maxPlayers,Users,'players'],
    ['Laufzeit',duration(data.uptime),Database],
    ['Serverport',data.port,Globe2],
    ['Anmeldung',data.onlineMode?'Online':'Offline',Shield]
  ]
  return <div className="ops">
    <div className="ops-metrics">{metrics.map(([label,value,Icon,target])=>{
      const Tag=target?'button':'div'
      return <Tag key={label} onClick={target?()=>go(target):undefined}>
        <Icon size={21}/><span>{label}<b>{value}</b></span>{target&&<ArrowRight size={16}/>}
      </Tag>
    })}</div>
    <div className="ops-dual">
      <div className="ops-stack">
        <Panel title="Serverbetrieb" icon={Settings2} action={<small>Obsidian {data.version}</small>}>
          {commands.map(([Icon,label,hint,run,disabled])=><button key={label} className="ops-cmd" onClick={run} disabled={busy||disabled}>
            <Icon size={18}/><span><b>{label}</b><small>{hint}</small></span><ArrowRight size={16}/>
          </button>)}
        </Panel>
        <Panel title="Plugins" icon={Puzzle} action={<small>{data.plugins.length} geladen</small>}>
          <div className="ops-tags">{data.plugins.map(name=><span key={name}><i/>{name}</span>)}
            {!data.plugins.length&&<small>Keine Plugins geladen</small>}</div>
        </Panel>
      </div>
      <div className="ops-stack">
        <Panel title="Ankündigung" icon={Megaphone}>
          <form onSubmit={e=>{e.preventDefault();ask('broadcast',{text:message.trim()},'An alle senden',message.trim(),()=>setMessage(''))}}>
            <textarea aria-label="Servernachricht" placeholder="Was sollen alle Spieler erfahren?" rows={4} value={message} onChange={e=>setMessage(e.target.value.replace(/[§\x00-\x1f\x7f]/g,' '))}/>
            <footer><small className={count>256?'ops-err':''}>{count} / 256 Zeichen</small>
              <button className="btn primary" disabled={busy||!message.trim()||count>256||!data.players.length}><Send size={15}/>An alle senden</button></footer>
            {!data.players.length&&<small>Derzeit ist niemand online.</small>}
          </form>
        </Panel>
        <Panel title="Server stoppen" icon={CircleStop} tone="ops-danger">
          <p>Alle Spieler verlieren die Verbindung. Das Dashboard endet mit dem Server.</p>
          <button className="btn danger" disabled={busy} onClick={()=>ask('stop',{},'Server stoppen','Laufende Matches werden abgebrochen. Zum Neustart musst du den Server lokal öffnen.')}>Server stoppen</button>
        </Panel>
      </div>
    </div>
    {modal}
  </div>
}

function Block({variant}) {
  const [top,left,right]=[
    ['#8bbe64','#986749','#694339'],['#e1b5ff','#9b6bd3','#613f94'],['#93e7dd','#51939c','#385f7c']
  ][variant]
  return <svg className="ops-cube" width="56" height="56" viewBox="0 0 32 32" aria-hidden="true">
    <path d="M2 9 16 2 30 9 16 16Z" fill={top}/>
    <path d="M2 9 16 16V31L2 24Z" fill={left}/>
    <path d="M16 16 30 9V24L16 31Z" fill={right}/>
    <path d="M2 9 16 16 30 9V13L26 15V17L22 19V17L16 20 12 18V20L8 18V16L2 13Z" fill={top} opacity=".68"/>
    <path d="M16 16 30 9V13L26 15V17L22 19V17L16 20Z" opacity=".22"/>
    <path d="M8 8 12 6 16 8 12 10ZM18 10 22 8 26 10 22 12ZM4 17 7 18.5V22L4 20.5ZM10 22 14 24V28L10 26Z" fill="white" opacity=".2"/>
    <path d="M18 22 21 20.5V23.5L18 25ZM24 21 28 19V22L24 24Z" opacity=".25"/>
  </svg>
}

function WorldCard({world,locked,ask,busy}) {
  const [value,setValue]=useState(null)
  const {name,radius,players}=world
  const dirty=value!==null&&Number(value)!==radius
  return <article className="ops-panel ops-world">
    <div className="ops-world-head">
      <Block variant={name==='lobby'?1:locked?2:0}/>
      <div><h3>{name}</h3><small>{players} Spieler · {format(radius)} Blöcke Radius</small></div>
    </div>
    {locked?<small className="ops-managed"><Lock size={15}/>Durch Practice verwaltet</small>:
      <form onSubmit={e=>{e.preventDefault();if(dirty)ask('border',{world:name,radius:Number(value)},'Grenze ändern',name+' erhält einen Radius von '+format(Number(value))+' Blöcken. Die Grenze darf keine Spieler ausschließen.',()=>setValue(null))}}>
        <label>Radius in Blöcken<input type="number" step="any" min={16} max={29999984} required value={value??radius} onChange={e=>setValue(e.target.value)}/></label>
        <button className="btn" disabled={busy||!dirty}>Ändern</button>
      </form>}
  </article>
}

export function Worlds({data,act}) {
  const {ask,busy,modal}=useOperation(act)
  const [search,setSearch]=useState('')
  const [name,setName]=useState('')
  const [creating,setCreating]=useState(false)
  const reserved=n=>data.practiceEnabled&&(/^practice([0-9]|[12][0-9]|3[01])$/.test(n)||n==='lobby')
  const taken=data.worlds.some(w=>w.name===name)||reserved(name)
  const worlds=data.worlds.filter(w=>w.name.toLowerCase().includes(search.trim().toLowerCase()))
  return <div className="ops">
    <WorldStudio data={data} act={act}/>
    <div className="ops-toolbar">
      <label className="ops-search"><Search size={16}/><input aria-label="Welten durchsuchen" type="search" placeholder="Welt suchen" value={search} onChange={e=>setSearch(e.target.value)}/></label>
      <small>{worlds.length} von {data.worlds.length}</small>
      <button className="btn primary" onClick={()=>setCreating(!creating)}>{creating?<><X size={16}/>Abbrechen</>:<><Plus size={16}/>Neue Welt</>}</button>
    </div>
    {creating&&<Panel title="Neue Welt" icon={Layers}>
      <form onSubmit={e=>{e.preventDefault();ask('createWorld',{name},'Welt erstellen','Die neue Welt „'+name+'“ wird auf dem laufenden Server angelegt.',()=>{setCreating(false);setName('');setSearch('')})}}>
        <input aria-label="Name der Welt" autoFocus required maxLength={48} pattern="[a-zA-Z0-9_\-]+" placeholder="z. B. training_01" value={name} onChange={e=>setName(e.target.value)}/>
        <footer><small>{taken?'Dieser Name ist belegt oder reserviert.':'Buchstaben A–Z, Zahlen, Bindestrich und Unterstrich'}</small>
          <button className="btn primary" disabled={busy||taken||!name}>Erstellen</button></footer>
      </form>
    </Panel>}
    <div className="ops-worlds">{worlds.map(w=><WorldCard key={w.name} world={w} locked={w.managed??reserved(w.name)} ask={ask} busy={busy}/>)}</div>
    {!worlds.length&&<p>Keine passende Welt gefunden.</p>}
    {modal}
  </div>
}

const kits={
  classic:['Classic',Swords],nodebuff:['NoDebuff',Heart],combo:['Combo',Sparkles],builduhc:['BuildUHC',Hammer],
  boxing:['Boxing',Shield],sumo:['Sumo',Users],soup:['Soup',Soup],gapple:['Gapple',Heart],bedfight:['BedFight',Moon],
  fireballfight:['FireballFight',Flame],pearlfight:['PearlFight',Crosshair],archer:['Archer',BowArrow],
  bridge:['Bridge',Blocks],stickfight:['StickFight',Swords]
}
const knobs=[['horizontal','Horizontal'],['vertical','Vertikal'],['sprint','Sprintbonus'],['reach','Reichweite']]
function Tuning({combat,busy,ask}) {
  const [draft,setDraft]=useState({})
  const values={...combat,...draft}
  const dirty=knobs.some(([k])=>Number(values[k])!==combat[k])
  return <Panel title="Kampfwerte" icon={SlidersHorizontal}>
    <form onSubmit={e=>{
      e.preventDefault()
      if(!dirty)return
      const payload=Object.fromEntries(knobs.map(([k])=>[k,Number(values[k])]))
      ask('combat',payload,'Werte anwenden','Die Änderung gilt sofort für alle Welten, Kits und laufenden Duelle.',()=>setDraft({}))
    }}>
      {knobs.map(([key,label])=>{
        const [min,max]=key==='reach'?[1,6]:[0,2]
        const update=e=>setDraft({...draft,[key]:e.target.value})
        return <div className="ops-knob" key={key}>
          <label htmlFor={'ops-'+key}>{label}</label>
          <input aria-label={label+' einstellen'} type="range" min={min} max={max} step="0.01" value={values[key]||min} onChange={update}/>
          <input id={'ops-'+key} type="number" required min={min} max={max} step="any" value={values[key]} onChange={update}/>
        </div>
      })}
      <small>Globale Werte bis zum nächsten Neuladen. Gilt auch für laufende Duelle.</small>
      <footer><button type="button" className="btn" disabled={busy||!Object.keys(draft).length} onClick={()=>setDraft({})}>Verwerfen</button>
        <button className="btn primary" disabled={busy||!dirty}>Anwenden</button></footer>
    </form>
  </Panel>
}

export function Practice({data,act,go}) {
  const {ask,busy,modal}=useOperation(act)
  const [mode,setMode]=useState('Alle')
  const rows=useMemo(()=>{
    const groups=new Map()
    for (const q of data.queues) {
      if(mode!=='Alle'&&q.ranked!==(mode==='Ranked'))continue
      const row=groups.get(q.kit)??{kit:q.kit,waiting:0,playing:0}
      row.waiting+=q.waiting
      row.playing+=q.playing
      groups.set(q.kit,row)
    }
    return [...groups.values()].sort((a,b)=>b.waiting-a.waiting||b.playing-a.playing||a.kit.localeCompare(b.kit))
  },[mode,data.queues])
  const max=Math.max(1,...rows.map(r=>r.waiting+r.playing))
  const blocked=data.matches.length>0||data.queues.some(q=>q.waiting>0)
  return <div className="ops">
    <div className="ops-dual">
      <div className="ops-stack">
        <Panel icon={Swords} title="Warteschlangen" action={<button className="btn" onClick={()=>go('matches')}>Matches <ArrowRight size={15}/></button>}>
          {!data.practiceEnabled?<p>Practice ist deaktiviert.</p>:<>
            <div className="ops-tabs">{['Alle','Unranked','Ranked'].map(x=><button key={x} aria-pressed={x===mode} onClick={()=>setMode(x)}>{x}</button>)}</div>
            <div className="ops-kit ops-kit-head"><span>Kit</span><span>Warten</span><span>Spielen</span></div>
            {rows.map(({kit,waiting,playing})=>{
              const [label,Icon]=kits[kit]||[kit,Box]
              return <div className="ops-kit" key={kit}>
                <span><Icon size={17}/>{label}</span>
                <div className="ops-bar"><i style={{width:waiting/max*100+'%'}}/><i style={{width:playing/max*100+'%'}}/></div>
                <b>{waiting}</b><b>{playing}</b>
              </div>
            })}
            {!rows.length&&<p>Keine Warteschlangen verfügbar.</p>}
          </>}
        </Panel>
      </div>
      <div className="ops-stack">
        <Panel title={data.season||'Saison'} icon={Trophy} action={<small>{data.pvp?'PvP aktiv':'PvP aus'}</small>}>
          <p>{blocked?'Beende alle Matches und Warteschlangen vor dem Saisonwechsel.':'Beim Wechsel erhalten platzierte Spieler ihre Titel. Die Ranglisten beginnen neu.'}</p>
          <button className="btn" disabled={busy||blocked||!data.practiceEnabled} onClick={()=>ask('seasonNext',{},'Neue Saison starten','Die aktuelle Saison endet sofort. Die Ranglisten und Elo-Wertungen aller Kits werden zurückgesetzt. Dieser Schritt kann nicht rückgängig gemacht werden.')}>Neue Saison starten</button>
        </Panel>
        {data.combat&&<Tuning combat={data.combat} busy={busy} ask={ask}/>}
      </div>
    </div>
    {modal}
  </div>
}
