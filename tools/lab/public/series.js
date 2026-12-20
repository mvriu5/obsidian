// Private transport between the two loopback origins. Only the dashboard
// selected by the launcher can request series status, start or stop a run.
const target=document.body.dataset.parent
const camera=location.pathname==='/camera-feed'
const controls=location.pathname.endsWith('controls')
let recording=false
const channel=controls?'controls':'series'
let loading=false
const send=payload=>parent.postMessage({channel,...payload},target)
async function poll(){
 if(loading)return
 loading=true
 try{
  const res=await fetch(camera?'/api/camera':controls?(recording?'/api/record':'/api/state'):'/api/series',{headers:{'x-lab':'1'},signal:AbortSignal.timeout(3500)})
  if(!res.ok)throw Error()
  if(camera)parent.postMessage({channel:"camera",rows:await res.json()},target)
  else send({state:await res.json()})
 }catch{if(camera)parent.postMessage({channel:"camera",rows:null},target);else send({unavailable:true})}
 finally{loading=false}
}
if(!camera) window.addEventListener('message',async event=>{
 if(event.source!==parent||event.origin!==target||event.data?.channel!==channel)return
 const {request,input}=event.data
 if(controls&&typeof event.data.recording==='boolean'){recording=event.data.recording;return}
 const allowed=controls?['add','remove','clear','configure','command']:['start','stop']
 if(!allowed.includes(input?.action))return
 try{
  const res=await fetch('/api/action',{method:'POST',headers:{'x-lab':'1','Content-Type':'application/json'},
   body:JSON.stringify(input),signal:AbortSignal.timeout(controls?34000:6000)})
  const result=await res.json()
  send({request,error:result.ok?'':result.error||'Testaktion fehlgeschlagen.'})
 }catch{send({request,error:'Keine Antwort. Prüfe den Serienstatus.'})}
 poll()
})
async function cycle(){
 if(!camera||!document.hidden)await poll()
 setTimeout(cycle,camera||recording?100:controls?550:1000)
}
cycle()
