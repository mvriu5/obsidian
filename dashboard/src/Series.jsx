import React,{useEffect,useRef,useState} from 'react'
import {FlaskConical,Square,X} from 'lucide-react'
import {kits,maxPlayers} from '../../tools/lab/rules.mjs'
import './Series.css'

const origin='http://127.0.0.1:8765'
const tests='http://127.0.0.1:8767'
const scenarios={rotation:'Kit-Rotation',ranked:'Ranked',disconnect:'Verbindungsabbruch',party:'Party · 2v2',builduhc:'BuildUHC'}
const total=r=>r.count*r.limit/(r.scenario==='party'?4:2)

export default function Series({data,act,offline,go,children,recording}){
 const frame=useRef(null),dialog=useRef(null),serial=useRef(0)
 const [state,setState]=useState(null),[error,setError]=useState(''),[busy,setBusy]=useState(false)
 const [scenario,choose]=useState('rotation'),[count,setCount]=useState(4)
 const [confirm,ask]=useState(null),[retry,reload]=useState(0)
 const run=state?.run, active=run?.running, standalone=data.standaloneLab
 const step=scenario==='party'?4:2
 const online=data.labRunning
 const switching=['starting','stopping'].includes(data.labStatus)
 useEffect(()=>{
  if(!online){setState(null);setBusy(false);ask(null);return}
  function receive(e){
   if(e.origin!==origin||e.source!==frame.current?.contentWindow||e.data?.channel!=='series')return
   if(e.data.unavailable){setState(null);return}
   if(e.data.state){setState(e.data.state);return}
   if(e.data.request!==serial.current)return
   setBusy(false)
   setError(e.data.error)
   if(!e.data.error)dialog.current?.close()
  }
  window.addEventListener('message',receive)
  return ()=>window.removeEventListener('message',receive)
 },[online])
 useEffect(()=>{
  if(!busy)return
  const timer=setTimeout(()=>{setBusy(false);setError('Keine Antwort. Serienstatus prüfen.')},8000)
  return ()=>clearTimeout(timer)
 },[busy])
 function submit(input){
  if(offline||!state?.ready||busy)return
  setBusy(true);setError('')
  frame.current.contentWindow.postMessage({channel:'series',request:++serial.current,input},origin)
 }
 function open(stop=false){
  ask(stop?run.started:null)
  setError('')
  dialog.current.showModal()
 }
 function start(e){
  e.preventDefault()
  const fields=new FormData(e.currentTarget)
  submit({action:'start',scenario,count:Number(fields.get('count')),kit:fields.get('kit')||'builduhc',limit:Number(fields.get('limit')),ping:Number(fields.get('ping')),skill:fields.get('skill')||undefined})
 }
 const button=<button className="labShortcut" disabled={offline} onClick={()=>open()}><FlaskConical size={15}/>{active?'Testserie':'Test starten'}</button>
 return <>
  {online&&<iframe hidden key={retry} ref={frame} title="Teststatus" src={origin+(standalone?'/sandbox-series':'/series')}/>}
  {active&&<section className="runBanner" aria-label="Laufende Testserie">
   <strong><i className="dot"/> Testserie läuft</strong>
   <span>{scenarios[run.scenario]} · {run.count} Spieler</span>
   <progress max={total(run)} value={run.rounds}/>
   <span>{run.rounds} / {total(run)} Matches</span>
   {standalone?<button onClick={()=>go('matches')}>Matches ↗</button>:<a href={tests+'/#matches'} onClick={e=>{if(recording){e.preventDefault();go("replays")}else if(!window.confirm("Zum Testserver wechseln? Nicht exportierte Clips gehen verloren."))e.preventDefault()}}>{recording?"Zur Aufnahme":"Testmatches →"}</a>}
   <button disabled={offline||busy} onClick={()=>open(true)}><Square size={13}/> Stoppen</button>
  </section>}
  {children(button)}
  <dialog ref={dialog} className="seriesDialog" onClose={()=>ask(null)}>
   <div className="flex"><h2>{confirm?'Testserie stoppen?':active?'Testserie läuft':'Testserie'}</h2><button className="push" aria-label="Schließen" onClick={()=>dialog.current.close()}><X size={20}/></button></div>
   {offline?<p>Server nicht erreichbar.</p>:confirm?
    (confirm===run?.started&&active?<><p>Die laufende Serie wird abgebrochen und ihre Spieler werden getrennt.</p>
     <button className="btn danger" disabled={busy} onClick={()=>submit({action:'stop',started:confirm})}>Serie stoppen</button></>:<p>Diese Serie ist nicht mehr aktiv.</p>):
    !online?<><p>Die Tests laufen auf einem isolierten lokalen Server mit eigenen Welten und Statistiken. Die Testspieler starten erst nach deiner Bestätigung.</p>
     {data.labStatus==='failed'&&<p>Start fehlgeschlagen. Prüfe Node.js 22+ und die Ports 8765, 8767 und 25566.</p>}
     <button className="btn primary" disabled={switching} onClick={()=>act('labStart')}>{switching?'Bitte warten …':'Testumgebung starten'}</button></>:
    !state?.ready?<><p>Verbindung zum Testserver wird hergestellt …</p><button className="btn" onClick={()=>reload(v=>v+1)}>Erneut verbinden</button></>:
    <>{run&&<p role="status">{run.detail} · {run.rounds} / {total(run)} Matches · {run.errors} Fehler</p>}
     {active?<button className="btn danger" onClick={()=>ask(run.started)}>Serie stoppen</button>:
      state.manual?<p>Entferne zuerst die {state.manual} manuellen Testspieler über die Spielersteuerung.</p>:
      <form onSubmit={start}>
       <label>Szenario<select value={scenario} onChange={e=>{choose(e.target.value);if(e.target.value==='party')setCount(Math.ceil(count/4)*4)}}>{Object.entries(scenarios).map(([v,label])=><option key={v} value={v}>{label}</option>)}</select></label>
       <div className="pair"><label>Testspieler<input required type="number" name="count" value={count} min={step} step={step} max={maxPlayers} onChange={e=>setCount(e.target.value)}/></label>
        <label>Runden pro Gruppe<input required type="number" name="limit" min="1" max="100" defaultValue={kits.length}/></label></div>
       {scenario!=='builduhc'&&<label>{scenario==='rotation'?'Startkit':'Kit'}<select name="kit">{kits.map(k=><option key={k}>{k}</option>)}</select></label>}
       <label>Zusätzlicher Ping<select name="ping">{[0,-1,10,30,60,100,150].map(n=><option key={n} value={n}>{n<0?'Gemischt':n?n+' ms':'Aus'}</option>)}</select></label>
       <label>Spielstärke<select name="skill" defaultValue="mixed"><option value="mixed">Gemischt</option><option value="beginner">Anfänger</option><option value="average">Fortgeschritten</option><option value="expert">Experte</option><option value="">Fehlerfrei</option></select></label>
       <button className="btn primary" disabled={busy}>Testserie starten</button>
      </form>}
      {!standalone&&!active&&<button className="link" onClick={()=>{if(window.confirm('Testumgebung beenden und Testspieler trennen?'))act('labStop')}}>Testumgebung beenden</button>}
    </>}
   <div className="pair">
    <button className="btn" onClick={()=>{dialog.current.close();go('players','test')}}>Testspieler</button>
    <button className="btn" onClick={()=>{dialog.current.close();go('replays')}}>Replays</button>
   </div>
   {error&&<p role="alert">{error}</p>}
  </dialog>
 </>
}
