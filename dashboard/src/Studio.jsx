import React,{useEffect,useRef,useState} from 'react'
import {Head} from './Head'
import {kits} from '../../tools/lab/rules.mjs'
import {capture,save} from './clips.mjs'
import './Studio.css'

const origin='http://127.0.0.1:8765'
export function useStudio(data,page,notify,offline){
 const bridge=useRef(null),clip=useRef({frames:[],bytes:0}),ticket=useRef(0)
 const [state,update]=useState(null),[recording,record]=useState(false),[busy,lock]=useState(false)
 const enabled=!!(data?.labRunning&&(page||recording||busy))
 useEffect(()=>{
  if(!recording)return
  const warn=e=>{e.preventDefault();e.returnValue=''}
  window.addEventListener('beforeunload',warn)
  return ()=>window.removeEventListener('beforeunload',warn)
 },[recording])
 const post=payload=>bridge.current?.contentWindow?.postMessage({channel:'controls',...payload},origin)
 useEffect(()=>{
  if(!enabled){update(null);lock(false);record(false);return}
  function receive(e){
   if(e.origin!==origin||e.source!==bridge.current?.contentWindow||e.data?.channel!=='controls')return
   const {state:next,request,error,unavailable}=e.data
   if(unavailable){update(null);record(false);notify('Verbindung zur Testumgebung unterbrochen.',true);return}
   if(next){
    if(recording&&!capture(clip.current,next)){record(false);notify('Aufnahmelimit erreicht. Clip jetzt exportieren.')}
    if(page)update(next)
   }else if(request===ticket.current){
    lock(false);notify(error||'Testspieler aktualisiert.',!!error)
   }
  }
  window.addEventListener('message',receive)
  post({recording})
  return ()=>window.removeEventListener('message',receive)
 },[enabled,recording,page])
 useEffect(()=>{
  if(!busy)return
  const t=setTimeout(()=>{lock(false);notify('Keine Antwort vom Testserver.',true)},36000)
  return ()=>clearTimeout(t)
 },[busy])
 function action(input){
  if(!state?.serverReady||offline||state.run?.running||busy)return
  lock(true);post({input,request:++ticket.current})
 }
 const transport=enabled?<iframe ref={bridge} hidden title="Testspieler-Daten" onLoad={()=>post({recording})} src={origin+(data.standaloneLab?'/sandbox-controls':'/controls')}/>:null
 return {transport,clip,recording,record,busy,state,action,notify}
}

export function StartSandbox({data,act}){
 const waiting=['starting','stopping'].includes(data.labStatus)
 return <section className="pane studio">
  <h3>Isolierter Testserver</h3>
  <p>Testspieler und Aufnahmen laufen getrennt vom Hauptserver. Beim Start bleibt die Testwelt leer.</p>
  <button className="btn primary" disabled={waiting} onClick={()=>act('labStart')}>{waiting?'Bitte warten …':'Testumgebung starten'}</button>
 </section>
}

const labels={fight:'Kämpfen',approach:'Annähern',passive:'Passiv'}
function Settings({player,action}){
 function submit(e){
  e.preventDefault()
  const f=new FormData(e.target)
  action({action:player?'configure':'add',name:player?.name||f.get('name'),mode:f.get('mode'),target:f.get('target'),autoAccept:f.has('accept'),ping:+f.get('ping'),jitter:+f.get('jitter'),loss:+f.get('loss')})
 }
 return <form className="studio" onSubmit={submit}>
  {!player&&<label>Name<input name="name" pattern="[a-zA-Z0-9_]{3,16}" required placeholder="LabNova"/></label>}
  <div className="pair">
   <label>Verhalten<select name="mode" defaultValue={player?.mode}>{Object.entries(labels).map(([v,n])=><option key={v} value={v}>{n}</option>)}</select></label>
   <label>Ping in ms<input name="ping" required inputMode="numeric" pattern="0|[1-9][0-9]|1[0-4][0-9]|150" title="0 oder 10 bis 150 ms" defaultValue={player?.ping??0}/></label>
  </div>
  <details><summary>Netzwerksimulation</summary><div className="pair">
   <label>Jitter ± ms<input type="number" min="0" max="100" step="1" name="jitter" defaultValue={player?.jitter??0}/></label>
   <label>Verlust in %<input type="number" min="0" max="20" step="1" name="loss" defaultValue={player?.loss??0}/></label>
  </div><small>TCP-Verlust wird durch verzögerte Zustellung simuliert.</small></details>
  <label>Zielspieler<input name="target" defaultValue={player?.target} pattern="[a-zA-Z0-9_]{3,16}" placeholder="Automatisch"/></label>
  <label className="check"><input type="checkbox" name="accept" defaultChecked={player?.autoAccept}/> Duelle und Partys automatisch annehmen</label>
  <button className="btn primary">{player?'Verhalten speichern':'Testspieler hinzufügen'}</button>
 </form>
}

function Commands({player,action}){
 const [cmd,set]=useState('')
 const choices=player.status==='Lobby'?{queue:'Unranked beitreten',ranked:'Ranked beitreten',duel:'Herausfordern',accept:'Annehmen',deny:'Ablehnen',rematch:'Revanche','party invite':'Party einladen','party accept':'Party beitreten','party leave':'Party verlassen',spectate:'Zuschauen',leave:'Anfrage zurückziehen'}:{leave:'Verlassen'}
 const value=cmd||Object.keys(choices)[0]
 function submit(e){
  e.preventDefault()
  const f=new FormData(e.target)
  const line=value==='custom'?f.get('line'):[value,f.get('other'),f.get('kit')].filter(Boolean).join(' ')
  action({action:'command',name:player.name,line})
 }
 return <form className="studio" onSubmit={submit}>
  <label>Aktion<select value={value} onChange={e=>set(e.target.value)}>{Object.entries(choices).map(([v,n])=><option key={v} value={v}>{n}</option>)}<option value="custom">Practice-Befehl</option></select></label>
  {['duel','spectate','party invite'].includes(value)&&<input aria-label="Spielername" name="other" required placeholder="Spielername" pattern="[a-zA-Z0-9_]{3,16}"/>}
  {['queue','ranked','duel'].includes(value)&&<select aria-label="Kit" name="kit">{kits.map(k=><option key={k}>{k}</option>)}</select>}
  {value==='custom'&&<label>/obsidian<input name="line" required maxLength={80} placeholder="vote Sakura"/></label>}
  <button className="btn primary">Ausführen</button>
 </form>
}

export function TestPlayers({studio,data,act,go}){
 const {state,busy,action}=studio
 const [selected,select]=useState(null)
 if(!data.labRunning)return <StartSandbox data={data} act={act}/>
 if(!state)return <p>Verbinde mit dem Testserver …</p>
 const p=state.players.find(p=>p.name===selected)
 const locked=state.run?.running||busy||!state.serverReady
 return <div className="studioGrid">
  <section className="pane studio">
   <div className="flex"><h3>Testspieler · {state.players.length}/32</h3><button className="btn push" disabled={locked} onClick={()=>select(null)}>+ Hinzufügen</button></div>
   {!state.players.length&&<p>Noch keine Testspieler verbunden.</p>}
   {state.players.map(row=><button key={row.name} className="person" aria-pressed={p===row} onClick={()=>select(row.name)}><Head name={row.name}/><span>{row.name}<small>{row.status} · {row.map||'Lobby'}</small></span><small className="push">{row.ping} ms</small></button>)}
   {!!state.players.length&&<button className="btn danger" disabled={locked} onClick={()=>window.confirm('Alle Testspieler trennen?')&&action({action:'clear'})}>Alle trennen</button>}
   <button className="link" onClick={()=>go('replays')}>Replays & Diagnosen →</button>
  </section>
  <section className="pane studio">
   {state.run?.running&&<p>Während der Testserie steuert der Server die Testspieler.</p>}
   {p&&<div className="flex"><Head name={p.name} size={44}/><div><h2>{p.name}</h2><p>{p.activity} · {p.hp} HP · {p.attacks} Angriffe</p></div></div>}
   <fieldset disabled={locked} className="studio" key={p?.name||'add'}>
   {p?<><Commands player={p} action={action} key={p.status}/><details><summary>Verhalten einstellen</summary><Settings player={p} action={action}/></details>
    <button className="btn danger" onClick={()=>action({action:'remove',name:p.name})}>Verbindung trennen</button></>:<><h3>Neuer Testspieler</h3><Settings action={input=>{select(input.name);action(input)}}/></>}
   </fieldset>
  </section>
 </div>
}

export function Diagnostics({state,replay=false}){
 return <details className="pane studio"><summary>{replay?'Ereignisse im Clip':'Diagnosen · '+(state.reports?.length||0)+' Berichte'}</summary>
  {state.reports?.map((r,i)=><button key={i} className="btn" onClick={()=>save(r,'diagnose')}>{r.reason} · Export</button>)}
  {state.events.slice(-20).reverse().map((e,i)=><p key={i}>{e.time} · {e.text}</p>)}
 </details>
}
