import {TestPlayers} from './Studio'
import React, {useEffect, useRef, useState} from 'react'
import {
  Apple, ArrowUpRight, Axe, Ban, Box, Send, ChevronLeft, ChevronRight, Crown, Fish,
  FlaskConical, Heart, LogOut, MoveRight, Search, Shield,
  ShieldCheck, ShieldMinus, Signal, Sword, Swords, UserRound, Users
} from 'lucide-react'
import {Head} from './Head'
import {SlotEditor} from './Management'
import './Players.css'

const equipment = [
  [/sword|stick/,Sword,'#9bede4'], [/shield|helmet|leggings|boots|chestplate/,Shield,'#aedcff'],
  [/splash|potion|bottle/,FlaskConical,'#ff87ae'], [/apple|stew|bread|beef|pork/,Apple,'#ffd979'],
  [/fishing_rod/,Fish,'#92d8fb'], [/bow|arrow/,ArrowUpRight,'#ffcd83'], [/axe/,Axe,'#89e7cf']
]
const fallback=[null,Box,'#ceaeff']
const regions=[[5,6,7,8,45], Array.from({length:27},(_,i)=>9+i), Array.from({length:9},(_,i)=>36+i)]
const titles=['Rüstung & Nebenhand','Rucksack','Schnellzugriff']
const itemName=item=>item.replace('minecraft:','').replaceAll('_',' ')

function Inventory({player,admin,act}){
  const [picked,pick]=useState(null)
  const canEdit=admin&&player.editable
  useEffect(()=>{if(!canEdit)pick(null)},[canEdit])
  const slots=new Map(player.inventory.map(s=>[s.slot,s]))
  const info=slots.get(picked??(36+player.selected))
  return <><section className="plr-pack" aria-label="Inventar">
    {regions.map((row,i)=><div key={i} role="group" aria-label={titles[i]}>{row.map(slot=>{
      const stack=slots.get(slot)
      const [,Icon,color]=stack ? equipment.find(([pattern])=>pattern.test(stack.item))||fallback : fallback
      const label=stack ? itemName(stack.item)+' × '+stack.count:'Leer'
      return <button key={slot} type="button" className={slot===36+player.selected?'held':''} aria-label={'Platz '+slot+' · '+label}
        title={label} disabled={!stack&&!(canEdit&&slot>=9&&slot<=44)} aria-pressed={slot===picked} onClick={()=>pick(picked===slot?null:slot)} style={{color}}>
        {stack && <Icon size={16}/>}{stack?.count>1 && <small>{stack.count}</small>}
      </button>
    })}</div>)}
    <p>{info ? itemName(info.item)+' × '+info.count : picked!=null?'Leer':slots.size?'Gegenstand auswählen':'Inventar leer'}</p>
  </section>
    {canEdit&&picked>=9&&picked<=44
      ?<SlotEditor player={player} key={picked} slot={picked} stack={slots.get(picked)} act={act} close={()=>pick(null)}/>
      :admin&&<small>{canEdit?'Zum Bearbeiten einen Platz im Rucksack oder Schnellzugriff wählen.':'Inventar aktuell gesperrt. Zum Bearbeiten Match, Queue oder offenes Menü verlassen.'}</small>}
  </>
}

const states={lobby:'Lobby',queue:'Queue',fight:'Im Kampf',countdown:'Countdown',spectator:'Zuschauer',end:'Rundenende',online:'Online'}
const stages=[['all','Alle'],['match','Matches'],['queue','Queue'],['lobby','Lobby'],['admin','Admins']]
const hp=n=>Number(n||0).toLocaleString('de-DE',{maximumFractionDigits:1})
const lower=s=>s.toLowerCase()
const has=(list=[],name)=>list.some(n=>lower(n)===lower(name))
const confirmText={
  kick:['Kicken','Die aktuelle Verbindung endet. Ein späterer Beitritt ist möglich.'],
  ban:['Sperren','Der Spieler kann dem Server bis zur Entsperrung nicht mehr beitreten.'],
  leave:['Verlassen','Der Spieler verlässt die Queue oder das Match. Ein laufendes Duell kann als Niederlage gewertet werden.'],
  allow:['Zulassen','Der Name wird zur Whitelist hinzugefügt.'],
  disallow:['Entfernen','Der Name wird aus der Whitelist entfernt. Bei aktiver Whitelist entfällt die Freigabe.'],
  unban:['Entsperren','Der Name wird von der Sperrliste entfernt.'],
  move:['Verschieben','Der Spieler wird in die gewählte Welt versetzt.']
}

function Confirm({pending,close,act}){
  const dialog=useRef(null)
  const [busy,setBusy]=useState(false)
  const [title,copy]=confirmText[pending.key]||[pending.payload.enabled?'Whitelist aktivieren':'Whitelist deaktivieren',pending.payload.enabled?'Nur freigegebene Spieler dürfen beitreten.':'Auch Spieler ohne Freigabe dürfen beitreten.']
  useEffect(()=>{
    const d=dialog.current
    d.showModal()
    return ()=>d.close()
  },[])
  async function submit(){
    setBusy(true)
    try{
      if(await act(pending.key,pending.payload))close()
    }finally{setBusy(false)}
  }
  return <dialog ref={dialog} className="plr-modal" onCancel={e=>{e.preventDefault();if(!busy)close()}} aria-labelledby="plr-confirm">
    <strong id="plr-confirm">{title}?</strong>
    {pending.name && <div><Head name={pending.name} size={30}/>{pending.name}
      {pending.key==='move' && <><MoveRight size={16}/>{pending.payload.world}</>}
    </div>}
    <p>{copy}</p>
    <footer><button className="btn" disabled={busy} onClick={close}>Abbrechen</button>
    <button className={'btn '+(['kick','leave','ban','disallow'].includes(pending.key)?'danger':'primary')} onClick={submit} disabled={busy}>{busy?'Bitte warten …':title}</button></footer>
  </dialog>
}

function Detail({player:p,worlds,access,act,ask,go,back,admin}){
  const [tab,setTab]=useState('live')
  const [msg,setMsg]=useState('')
  const [busy,setBusy]=useState(false)
  const [dest,setDest]=useState('')
  const allowed=has(access?.allowed,p.name)
  const options=worlds.filter(w=>w.name!==p.world&&!w.arena&&!/^practice\d+$/.test(w.name))
  const request=(key,payload={id:p.id})=>ask({key,payload,name:p.name,session:p.id,match:p.matchId,status:p.status,world:p.world})
  async function send(e){
    e.preventDefault()
    if(!msg.trim()||busy)return
    setBusy(true)
    try{
      if(await act('message',{id:p.id,text:msg.trim()}))setMsg('')
    }finally{setBusy(false)}
  }
  return <aside className="plr-detail" aria-label="Spielerprofil">
    <button className="btn plr-back" onClick={back}><ChevronLeft size={15}/> Liste</button>
    <div className="plr-hero"><Head name={p.name} size={54}/><div>
      <strong>{p.name}{p.admin && <Crown size={16} color="#f4cb73" aria-label="Admin"/>}</strong>
      <small>{states[p.status]} · {p.world}</small>
    </div></div>
    <div className="plr-bars">
      <span><Heart size={15} fill="currentColor"/>{hp(p.hp)} HP</span>
      <span><Signal size={15}/>{p.ping} ms</span>
      <span>{p.verified?'UUID bestätigt':'Offline-Profil'}</span><span>{p.signedSkin?'Skin mit Signatur':'Standard-Skin'}</span>
      <span><Swords size={15}/>{p.elo??'–'} Elo</span>
    </div>
    <div className="plr-sub">{[['live','Live'],['pack','Inventar'],['admin','Verwalten']].map(([key,title])=>
      <button key={key} aria-pressed={tab===key} onClick={()=>setTab(key)}>{title}</button>)}</div>
    <div className="plr-body">
      {tab==='live' && <>
        {p.matchId!=null && <button className="plr-match" onClick={()=>go('matches',p.matchId)}>
          <Swords size={17}/> Match #{p.matchId} · {p.kit||states[p.status]} <ArrowUpRight size={15}/>
        </button>}
        <dl>
          <dt>Position</dt><dd>{[p.x,p.y,p.z].map(Math.floor).join(' / ')}</dd>
          <dt>Kit</dt><dd>{p.kit||'–'}</dd>
          {p.matchId!=null && <><dt>Treffer / Combo</dt><dd>{p.hits} / {p.combo}</dd><dt>Schaden</dt><dd>{hp(p.damage)}</dd></>}
          <dt>Rolle</dt><dd>{p.admin?'Admin':'Spieler'}</dd>
          <dt>Whitelist</dt><dd>{allowed?'Eingetragen':'Kein Eintrag'}</dd>
        </dl>
        <form onSubmit={send}><input aria-label="Private Nachricht" placeholder="Private Nachricht …" value={msg} disabled={busy} maxLength={120} onChange={e=>setMsg(e.target.value)}/>
          <button type="submit" className="btn primary" aria-label="Senden" disabled={!msg.trim()||busy}><Send size={16}/></button>
        </form>
      </>}
      {tab==='pack' && (p.inventory ? <Inventory player={p} act={act} admin={admin}/> : <p>Inventar nicht verfügbar</p>)}
      {tab==='admin' && <div className="plr-tools">
        {p.matchId!=null || ['queue','spectator','end'].includes(p.status)
          ? <button className="btn" onClick={()=>request('leave')}><LogOut size={15}/>{p.status==='queue'?'Queue verlassen':p.status==='spectator'?'Zuschauen beenden':'Match verlassen'}</button>
          : <div className="plr-move">
            <select aria-label="Zielwelt" value={dest} onChange={e=>setDest(e.target.value)}>
              <option value="">{options.length?'Zielwelt wählen':'Keine Zielwelt'}</option>
              {options.map(w=><option key={w.name}>{w.name}</option>)}
            </select>
            <button className="btn" disabled={!options.some(w=>w.name===dest)} onClick={()=>request('move',{id:p.id,world:dest})}>Verschieben</button>
          </div>}
        <button className="btn" onClick={()=>request(allowed?'disallow':'allow',{name:p.name})}>
          {allowed?<ShieldMinus size={16}/>:<ShieldCheck size={16}/>}{allowed?'Von Whitelist entfernen':'Zur Whitelist hinzufügen'}
        </button>
        <div><button className="btn" onClick={()=>request('kick')}><LogOut size={15}/>Kicken</button>
        <button className="btn danger" onClick={()=>request('ban',{name:p.name})}><Ban size={15}/> Sperren</button></div>
      </div>}
    </div>
  </aside>
}
function Access({access,players,ask}){
  const [name,setName]=useState('')
  const [query,search]=useState('')
  const valid=/^[a-zA-Z0-9_]{1,16}$/.test(name)
  const request=(key,value)=>ask({key,payload:{name:value},name:value})
  return <section className="plr-access">
    <div><div><strong>Whitelist {access.whitelist?'aktiv':'inaktiv'}</strong>
      <p>{access.whitelist?'Beitritt nur für freigegebene Spieler.':'Eine Freigabe ist aktuell nicht erforderlich.'}</p>
    </div><button className="btn" onClick={()=>ask({key:'whitelist',payload:{enabled:!access.whitelist}})}>{access.whitelist?'Deaktivieren':'Aktivieren'}</button></div>
    <div>
      <input placeholder="Spielername" aria-label="Spielername" value={name} onChange={e=>setName(e.target.value.trim())} maxLength={16}/>
      <button className="btn primary" disabled={!valid||has(access.allowed,name)} onClick={()=>request('allow',name)}>Zulassen</button>
      <button className="btn danger" disabled={!valid||has(access.banned,name)} onClick={()=>request('ban',name)}>Sperren</button>
    </div>
    {name&&!valid&&<p>Verwende nur Buchstaben A–Z, Ziffern und Unterstriche.</p>}
    <label className="plr-search"><Search size={16}/><input aria-label="Zugangslisten filtern" placeholder="Listen durchsuchen …" value={query} onChange={e=>search(e.target.value)}/></label>
    {['allowed','banned'].map(key=>{
      const list=access[key]||[],ban=key==='banned'
      const filtered=list.filter(n=>lower(n).includes(lower(query)))
      return <section key={key}>
        <strong>{ban?'Sperrliste':'Whitelist'} · {list.length}</strong>
        {!filtered.length && <p>{list.length?'Kein Treffer':'Keine Einträge'}</p>}
        {filtered.map(n=><div key={n}>
          <Head name={n} size={29}/><span>{n}{players.some(p=>lower(p.name)===lower(n))&&<small> · online</small>}</span>
          <button className="btn" onClick={()=>request(ban?'unban':'disallow',n)}>{ban?'Entsperren':'Entfernen'}</button>
        </div>)}
      </section>
    })}
  </section>
}

const perPage=30
export default function Players({data,act,go,focusId,studio}){
  const players=data.players||[]
  const [query,search]=useState('')
  const [sort,order]=useState('name')
  const [filter,choose]=useState('all')
  const [selected,select]=useState(focusId)
  const [pending,ask]=useState(null)
  useEffect(()=>{
    if(pending?.session==null)return
    const current=players.find(p=>p.id===pending.session)
    if(!current||current.name!==pending.name||current.matchId!==pending.match||
       current.status!==pending.status||current.world!==pending.world) ask(null)
  },[players,pending])
  const [page,setPage]=useState(0)
  const [access,setAccess]=useState(false)
  const change=()=>{setPage(0);select(null)}
  useEffect(()=>{
    if(focusId==="test"){select(null);setAccess(false);return}
    if(focusId!=null){select(focusId);setAccess(false);choose('all');search('');setPage(0)}
  },[focusId])
  const matches=(p,key)=>key==='all'||(key==='admin'?p.admin:key==='match'?p.matchId!=null:p.status===key)
  const filtered=players.filter(p=>matches(p,filter)&&lower([p.name,p.world,p.kit].join(' ')).includes(lower(query.trim())))
  filtered.sort((a,b)=>(sort==='name'?0:b[sort]-a[sort])||a.name.localeCompare(b.name))
  const pages=Math.ceil(filtered.length/perPage), index=Math.max(0,Math.min(pages-1,page))
  const visible=filtered.slice(index*perPage,index*perPage+perPage)
  const player=selected==null ? visible[0] : filtered.find(p=>String(p.id)===String(selected))
  return <div className="plr">
    <div className="plr-nav">
      <button aria-pressed={!access&&focusId!=="test"} onClick={()=>{go("players");setAccess(false);select(null)}}><Users size={17}/>Online · {players.length}</button>
      <button aria-pressed={focusId==="test"} onClick={()=>go("players","test")}>Testspieler</button>
      <button aria-pressed={access&&focusId!=="test"} onClick={()=>{go("players");setAccess(true)}}><Shield size={17}/>Zugriff</button>
    </div>
    {focusId==="test"?<TestPlayers {...{studio,data,act,go}}/>:access ? <Access access={data.access||{}} players={players} ask={ask}/> :
      <div className={'plr-grid'+(selected!=null?' expanded':'')}>
        <section className="plr-list">
          <div className="plr-filters">
            <label className="plr-search"><Search size={16}/><input value={query} onChange={e=>{search(e.target.value);change()}} placeholder="Name, Welt oder Kit …" aria-label="Spieler suchen"/></label>
            <select aria-label="Sortierung" value={sort} onChange={e=>{order(e.target.value);change()}}>
              <option value="name">Name A–Z</option><option value="ping">Ping ↓</option><option value="elo">Elo ↓</option><option value="hp">Leben ↓</option>
            </select>
          </div>
          <div className="plr-stage">{stages.map(([key,title])=><button key={key} aria-pressed={filter===key} onClick={()=>{choose(key);change()}}>{title} <small>{players.filter(p=>matches(p,key)).length}</small></button>)}</div>
          {visible.map(p=><button key={p.id} className="plr-row" aria-pressed={p.id===player?.id} onClick={()=>select(p.id)}>
            <Head name={p.name} size={35}/>
            <span className="plr-who"><b>{p.name}{p.admin&&<Crown size={13} color="#f4cb73" aria-label="Admin"/>}</b><small>{p.world}{p.kit?' · '+p.kit:''}</small></span>
            <span className={'plr-badge '+p.status}>{states[p.status]}</span>
            <span className="plr-ping" style={{color:p.ping>125?'var(--red)':p.ping>65?'#f4cb73':'var(--green)'}}><Signal size={14}/>{p.ping} ms</span>
            <ChevronRight className="plr-caret" size={16}/>
          </button>)}
          {!visible.length&&<div className="plr-empty"><Users size={32}/><strong>{players.length?'Keine Treffer':'Niemand online'}</strong>
            {players.length?<button className="btn" onClick={()=>{search('');choose('all');change()}}>Filter löschen</button>:<span>Neue Verbindungen erscheinen hier automatisch.</span>}
          </div>}
          {pages>1&&<div className="plr-pages"><button className="btn" disabled={!index} onClick={()=>{setPage(index-1);select(null)}} aria-label="Zurück"><ChevronLeft size={16}/></button>{index+1} / {pages}<button className="btn" disabled={index+1>=pages} onClick={()=>{setPage(index+1);select(null)}} aria-label="Weiter"><ChevronRight size={16}/></button></div>}
        </section>
        {player ? <Detail key={player.id} player={player} admin={data.operations?.role==='admin'} worlds={data.worlds||[]} access={data.access} act={act} ask={ask} go={go} back={()=>select(null)}/> :
          <section className="plr-detail plr-empty"><UserRound size={32}/><strong>{selected==null?'Spielerprofil':'Spieler nicht mehr online'}</strong>
            {selected==null?<span>Wähle einen Spieler für Details und Aktionen.</span>:<button className="btn" onClick={()=>select(null)}>Zur Liste</button>}
          </section>}
      </div>}
    {pending&&<Confirm pending={pending} close={()=>ask(null)} act={act}/>}
  </div>
}
