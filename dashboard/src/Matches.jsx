import Camera from './Camera'
import React, { useEffect, useState } from 'react'
import { ArrowLeft, ChevronRight, Clock3, Eye, Heart, Map as MapIcon, Search, Swords, Trophy, X } from 'lucide-react'
import { Head } from './Head'
import './Matches.css'

// Top-view projection from tools/lab/public/atlas.js. Each image retains
// its own padding and scale so markers stay aligned at all viewport sizes.
export const maps = [
  ["Citadel",-25,-20,1301,1020,25.5],
  ["Oasis",-28,-26,1119,1021,19.615384615384617],
  ["Glacier",-31,-24,1339,1020,21.25],
  ["Highlands",-33,-27,1266,1020,18.88888888888889],
  ["Zenith",-36,-29,1284,1020,17.586206896551722],
  ["Ember",-37,-32,1196,1020,15.9375],
  ["Dohyo",-20,-21,996,1020,24.285714285714285],
  ["Sakura",-33,-30,1139,1020,17],
  ["Reef",-28,-21,1385,1020,24.285714285714285],
  ["Eclipse",-35,-27,1342,1020,18.88888888888889]
]
const phase = {fight:'Live',countdown:'Countdown',end:'Rundenende'}
const kits = {builduhc:'BuildUHC',nodebuff:'NoDebuff',bedfight:'BedFight',fireballfight:'FireballFight',pearlfight:'PearlFight',stickfight:'StickFight'}
const kitLabel = k => kits[k] || (k ? k[0].toUpperCase()+k.slice(1) : '–')
const image = (index,top=false) => '/maps/'+(index+1)+(top?'-top':'')+'.png'
const pad = n => String(n).padStart(2,'0')
const clock = seconds => pad(Math.floor(seconds/60))+':'+pad(seconds%60)
const colors = ['#76d7ff','#ff8baf','#facc70','#a997ff','#75ebc3','#f69d70','#e690ff','#e1ef8c']
const tint = (m,i) => colors[m.teams ? i%2 : i%colors.length]
const roundKey = m => [m.id,m.startTick,...m.players].join('-')
const isOut = p => !p || p.status==='spectator'
const hpText = p => Number(p.hp).toLocaleString('de-DE',{maximumFractionDigits:1})
function MatchHeader({m}) {
  return <div className="om-head">
    <strong>#{pad(m.id)}</strong>
    <span className={'om-status is-'+m.phase}>{phase[m.phase] || m.phase}</span>
    {m.ranked && <Trophy aria-label="Ranked" size={15} color="#f4cb73"/>}
    <span className="om-watch"><Eye size={14}/>{m.spectators.length}</span>
    <span><Clock3 size={14}/>{m.phase==='countdown'&&m.countdown!=null?m.countdown+' s':clock(m.seconds)}</span>
  </div>
}

function Health({p}){
  return <div className="om-hp" aria-label={hpText(p)+' von 20 Lebenspunkten'}>
    <i><i style={{width:Math.max(0,Math.min(100,p.hp*5))+'%'}}/></i>
    <b><Heart size={12} fill="currentColor"/>{hpText(p)}</b>
  </div>
}

function MatchCard({m,players,open}) {
  return <button type="button" className="om-card" onClick={open}>
    <MatchHeader m={m}/>
    <div className="om-hero">
      <img src={image(m.mapIndex)} alt="" loading="lazy"/>
      <div><small>{m.ranked?'Ranked':'Unranked'} · {kitLabel(m.kit)}</small>
        <strong>{m.map}</strong></div>
      <ChevronRight size={20}/>
    </div>
    <div className="om-duel">
      {m.players.map((id,i)=>{
        const p=players.get(id)
        return <div key={id} style={{'--side':tint(m,i)}}>
          <div className="om-name">{p&&<Head name={p.name} size={24}/>}<b>{p?.name||'Offline'}</b></div>
          {isOut(p)?<small>{p?'Ausgeschieden':'Getrennt'}</small>:<><Health p={p}/><small>{p.hits} Treffer · {p.ping} ms</small></>}
        </div>
      })}
    </div>
  </button>
}

export function Radar({index,roster=[],m,onPlayer}){
  const [name,left,top,w,h,scale]=maps[index]
  return <div className="om-radar">
    <div style={{width:'min(100%, '+(w/h*52)+'vh)',aspectRatio:w+'/'+h}}>
      <img src={image(index,true)} alt={name+' von oben'}/>
      {roster.map((p,i)=>{
        if(isOut(p)||!Number.isFinite(p.x)||!Number.isFinite(p.z))return null
        return <button key={p.id} type="button" className="om-marker"
          aria-label={p.name} title={p.name+' · '+hpText(p)+' HP'}
          style={{left:(p.x-left)*scale/w*100+'%',top:(p.z-top)*scale/h*100+'%','--side':tint(m,i)}}
          onClick={()=>onPlayer(p.id)}>
          <span style={{transform:'rotate('+(p.yaw||0)+'deg)'}}/>
          <Head name={p.name} size={20}/>
        </button>
      })}
    </div>
  </div>
}

function Round({m,players,go,act,sandbox}){
  const [camera,showCamera]=useState(false)
  const [confirm,setConfirm]=useState(false)
  const [pending,setPending]=useState(false)
  const roster=m.players.map(id=>players.get(id))
  const onPlayer=id=>go('players',id)
  async function cancel(){
    setPending(true)
    try{
      if(await act('endMatch',{id:m.id,players:m.players,startTick:m.startTick})) go('matches')
    } finally {setPending(false);setConfirm(false)}
  }
  return <div className="om-detail">
    <div className="om-detailbar"><MatchHeader m={m}/><h3>{m.map} · {kitLabel(m.kit)}</h3>
      <span>{m.ranked?'Ranked':'Unranked'} · {m.teams?m.players.length/2+'v'+m.players.length/2:m.players.length>2?'FFA':'1v1'}</span>
    </div>
    <div className="om-columns">
      <div className="om-box">
        <div className="om-tabs cameraMode">{['Karte','3D-Kamera'].map((name,i)=><button key={name} aria-pressed={camera===!!i} onClick={()=>showCamera(!!i)}>{name}</button>)}</div>
        {camera?<Camera live match={m} roster={roster} sandbox={sandbox}/>:<>
        <Radar index={m.mapIndex} roster={roster} m={m} onPlayer={onPlayer}/>
        <footer><MapIcon size={15}/>Grundkarte · Live-Positionen und Blickrichtung</footer></>}
      </div>
      <div className="om-roster">
        {roster.map((p,i)=>!p?<div className="om-box om-offline" key={m.players[i]}>Verbindung getrennt</div>:
          <button type="button" className="om-player" key={p.id} onClick={()=>onPlayer(p.id)} style={{'--side':tint(m,i)}}>
            <div className="om-name"><Head name={p.name} size={36}/><div>
              <b>{p.name}</b>
              <small>{m.teams?'Team '+(i%2+1)+' · ':''}{p.elo??'–'} Elo · {p.ping} ms</small>
            </div><ChevronRight size={18}/></div>
            {isOut(p)?<small>Ausgeschieden</small>:<Health p={p}/>}
            <div className="om-stats">
              <small>Treffer<b>{p.hits}</b></small><small>Kombo<b>{p.combo}</b></small>
              <small>Schaden<b>{Number(p.damage).toFixed(1).replace('.',',')}</b></small>
            </div>
          </button>)}
        {m.spectators.length>0&&<div className="om-viewers"><Eye size={16}/> {m.spectators.map(id=>players.has(id)&&
          <button key={id} className="btn" onClick={()=>onPlayer(id)}>{players.get(id).name}</button>)}</div>}
        {m.phase!=='end'&&(confirm?
          <div className="om-confirm om-box" role="group" aria-label="Abbruch bestätigen">
            <strong>Match #{pad(m.id)} ohne Wertung beenden?</strong>
            <div><button className="btn" disabled={pending} onClick={()=>setConfirm(false)}>Zurück</button>
              <button className="btn danger" disabled={pending} onClick={cancel}>Jetzt abbrechen</button></div>
          </div>:<button className="btn danger" onClick={()=>setConfirm(true)}>Match abbrechen</button>)}
      </div>
    </div>
  </div>
}

function Gallery({matches,onSelect,go}) {
  const [selected,setSelected]=useState(null)
  const playing=matches.filter(m=>m.mapIndex===selected)
  if(selected!==null)return <>
    <div className="om-toolbar">
      <button className="btn" onClick={()=>setSelected(null)}><ArrowLeft size={16}/> Alle Karten</button>
      <h3>{maps[selected][0]}</h3>
    </div>
    <div className="om-columns">
      <div className="om-box"><Radar index={selected}/><footer>Grundkarte · Nordansicht</footer></div>
      <div className="om-roster">
        <div className="om-box om-preview"><img src={image(selected)} alt={maps[selected][0]}/></div>
        {selected===6?<small>Feste Arena für Sumo und StickFight</small>:<code>/obsidian vote {maps[selected][0]}</code>}
        {playing.map(m=><button className="btn" key={m.id} onClick={()=>onSelect(m.id)}>#{pad(m.id)} · {kitLabel(m.kit)} ansehen <ChevronRight size={16}/></button>)}
      </div>
    </div>
  </>
  return <>
    {!matches.length&&<div className="om-idle"><Swords size={24}/><div>
      <strong>Derzeit läuft kein Match</strong><small>Neue Duelle erscheinen hier automatisch.</small></div>
    </div>}
    <div className="om-gallery">{maps.map(([name],index)=>{
      const count=matches.filter(m=>m.mapIndex===index).length
      return <button key={name} type="button" className="om-tile" onClick={()=>setSelected(index)}>
        <img src={image(index)} alt="" loading="lazy"/>
        <div><strong>{name}</strong>{count>0&&<small>{count} live</small>}<ChevronRight size={16}/></div>
      </button>
    })}</div>
  </>
}

export default function Matches({data,act,go,focusId}){
  const [query,setQuery]=useState('')
  const [mode,setMode]=useState('')
  const [kit,setKit]=useState('')
  const [gallery,setGallery]=useState(false)
  const matches=data?.matches||[]
  const players=new Map((data?.players||[]).map(p=>[p.id,p]))
  const search=query.trim().toLowerCase()
  const focused=matches.find(m=>m.id===Number(focusId))
  const [selection,setSelection]=useState(null)
  // Arena numbers can be reused. Never switch an open view to a new
  // match in the same slot without an explicit user choice.
  useEffect(()=>{
    if(!focusId)setSelection(null)
    else if(focused&&selection?.id!==focused.id)setSelection({id:focused.id,key:roundKey(focused)})
  },[focusId,focused,selection])
  const open=id=>go('matches',id)
  const back=()=>{setSelection(null);go('matches')}
  if(focusId)return <section className="om-root">
    <button className="btn" onClick={back}><ArrowLeft size={16}/> Alle Matches</button>
    {focused && (selection?.id!==focused.id || selection.key===roundKey(focused))?
      <Round sandbox={data.standaloneLab} key={roundKey(focused)} m={focused} players={players} go={go} act={act}/>:<div className="om-idle">Dieses Match ist beendet.</div>}
  </section>
  const filtered=matches.filter(m=>(!mode || (mode==='ranked' ? m.ranked : !m.ranked))
    &&(!kit||m.kit===kit)
    &&(!search||[m.map,m.kit,'#'+pad(m.id),...m.players.map(id=>players.get(id)?.name)].join(' ').toLowerCase().includes(search)))
  const allKits=[...new Set([...matches.map(m=>m.kit),...(kit?[kit]:[])])].sort()
  return <section className="om-root">
    <div className="om-toolbar">
      <div className="om-tabs">
        <button aria-pressed={!gallery} onClick={()=>setGallery(false)}><Swords size={16}/> Matches <b>{matches.length}</b></button>
        <button aria-pressed={gallery} onClick={()=>setGallery(true)}><MapIcon size={16}/> Karten <b>{maps.length}</b></button>
      </div>
      {!gallery&&matches.length>0&&<>
        <label className="om-search"><Search size={16}/><input aria-label="Match suchen" value={query} onChange={e=>setQuery(e.target.value)} placeholder="Spieler, Karte, Kit …"/>
          {query&&<button aria-label="Suche löschen" onClick={()=>setQuery('')}><X size={15}/></button>}</label>
        <select aria-label="Modus" value={mode} onChange={e=>setMode(e.target.value)}>
          <option value="">Alle Modi</option><option value="ranked">Ranked</option><option value="unranked">Unranked</option>
        </select>
        <select aria-label="Kit" value={kit} onChange={e=>setKit(e.target.value)}>
          <option value="">Alle Kits</option>{allKits.map(k=><option key={k} value={k}>{kitLabel(k)}</option>)}
        </select>
      </>}
    </div>
    {gallery||!matches.length?<Gallery matches={matches} onSelect={open} go={go}/>:
      filtered.length?<div className="om-grid">{filtered.map(m=><MatchCard key={roundKey(m)} m={m} players={players} open={()=>open(m.id)}/>)}</div>:
      <div className="om-idle">Keine passenden Matches.<button className="btn" onClick={()=>{setKit('');setQuery('');setMode('')}}>Filter löschen</button></div>}
  </section>
}
