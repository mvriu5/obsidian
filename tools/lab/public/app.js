'use strict';
const $ = id => document.getElementById(id);
const modes = { fight: 'Kämpfen', approach: 'Annähern', passive: 'Passiv' };
const kits = { classic: 'Classic', nodebuff: 'NoDebuff', combo: 'Combo', builduhc: 'BuildUHC' };
const add = $('add').elements, config = $('configure').elements, run = $('run').elements;
const serverMetrics = document.createElement('div');
serverMetrics.id = 'serverMetrics';
serverMetrics.className = 'metrics';
document.querySelector('.layout').before(serverMetrics);
const scenarios = Object.fromEntries([...run.scenario.options].map(opt => [opt.value,opt.text]));
for (const select of document.querySelectorAll('select[name=mode],select[name=kit]')) {
  for (const [value,text] of Object.entries(select.name==='kit'?kits:modes)) select.add(new Option(text,value));
}

let state, selected, online=false, pending=false, paused=false, timer, requestId=0;
function element(type,text,css) {
  const node=document.createElement(type);
  if(text!==undefined) node.textContent=text;
  if(css) node.className=css;
  return node;
}
function toast(text, error=false) {
  clearTimeout(timer);
  $('toast').textContent=text;
  $('toast').classList.toggle('error',error);
  $('toast').hidden=false;
  timer=setTimeout(()=>{ $('toast').hidden=true; },5000);
}
function metrics(node, data) {
  node.replaceChildren(...Object.entries(data).map(([label,value])=>{
    const div=element('div',label);
    div.append(element('strong',value??'–'));
    return div;
  }));
}
function status() {
  const ready=online && state?.serverReady;
  const busy=state?.run?.running;
  const count=state?.players.length||0;
  $('connection').textContent=!online?'Lab offline':ready?'Server bereit':'Server nicht bereit';
  $('connection').classList.toggle('live',!!ready);
  $('options').disabled=!!busy || pending;
  $('start').hidden=!!busy;
  $('start').disabled=!ready || pending || count>0;
  $('stop').hidden=!busy;
  $('stop').disabled=!online || pending;
  $('clear').disabled=!online || pending || !count || busy;
  $('copy').disabled=!online;
  for(const button of document.querySelectorAll('#control button,#add button')) {
    button.disabled=!ready || busy || pending;
  }
  $('scenarioHint').textContent=busy?'Beim Stoppen werden die automatischen Testspieler getrennt.':
    count?'Vor dem Start alle Testspieler trennen und selbst den Server verlassen.':
    'Verlasse den Server vor dem Start. Die Serie verbindet eigene Testspieler. Runden gelten pro Gruppe.';
}
function selectPlayer(name) {
  const player=state.players.find(p=>p.name===name);
  if(selected!==player?.name && player) {
    config.mode.value=player.mode;
    config.target.value=player.target||'';
    config.autoAccept.checked=player.autoAccept;
    $('selected').textContent=player.name+' steuern';
    $('command').reset();
  }
  selected=player?.name;
  $('control').hidden=!selected || state.run?.running;
  for(const child of $('players').children) child.setAttribute('aria-pressed',String(child.dataset.name===selected));
}
function roster() {
  $('empty').hidden=!!state.players.length;
  $('total').textContent=state.connected+' verbunden';
  const list=$('players');
  const existing=new Map([...list.children].map(node=>[node.dataset.name,node]));
  for(const p of state.players) {
    let row=existing.get(p.name);
    if(!row) {
      row=element('button');
      row.dataset.name=p.name;
      row.append(element('span',p.name.slice(0,2).toUpperCase(),'avatar'),element('span',p.name,'name'),element('span','','hp'));
      row.children[1].append(element('small'));
      row.addEventListener('click',()=>selectPlayer(p.name));
      list.append(row);
    }
    existing.delete(p.name);
    row.querySelector('small').textContent=[p.status,kits[p.kit],modes[p.mode]].filter(Boolean).join(' · ');
    row.querySelector('.hp').textContent=Number.isFinite(p.hp)?'♥ '+Number(p.hp.toFixed(1)):'–';
    row.disabled=!!state.run?.running || pending;
  }
  for(const node of existing.values()) node.remove();
  selectPlayer(state.players.some(p=>p.name===selected)?selected:state.players[0]?.name);
}
function log() {
  if(paused || !state) return;
  const events=$('events');
  const rows=state.events.slice(-80).reverse().map(e=>{
    const li=element('li');
    li.append(element('time',new Date(e.time).toLocaleTimeString('de-DE')),element('span',e.text));
    return li;
  });
  events.replaceChildren(...(rows.length?rows:[element('li','Noch keine Ereignisse.')]));
}
function render() {
  $('address').textContent='127.0.0.1:'+state.port;
  const m=state.metrics||{};
  metrics(serverMetrics,{TPS:m.tps,MSPT:m.mspt,'Spieler gesamt':m.players,'RAM (MiB)':m.memoryMiB});
  roster();
  const r=state.run;
  $('runState').textContent=!r?'Inaktiv':r.running?'Läuft':r.errors?'Fehler':'Beendet';
  $('runState').classList.toggle('live',!!r?.running);
  $('results').hidden=!r;
  if(r) {
    const total=r.count*r.limit/(r.scenario==='party'?4:2);
    $('summary').textContent=scenarios[r.scenario]+' · '+r.count+' Spieler';
    metrics(document.querySelector('#results .metrics'),{Matches:r.rounds+' / '+total,Siege:r.wins,Niederlagen:r.losses,Fehler:r.errors});
    $('detail').textContent=r.detail;
  }
  log();
  status();
}
async function refresh() {
  const id=++requestId;
  try {
    const response=await fetch('/api/state',{cache:'no-store',headers:{'X-Lab':'1'},signal:AbortSignal.timeout(4000)});
    if(!response.ok) throw Error('Lab nicht erreichbar');
    const data=await response.json();
    if(id!==requestId) return;
    online=true;
    state=data;
    render();
  } catch {
    if(id===requestId) {online=false;status();}
  }
}
async function action(action,fields={}) {
  if(pending || !online) return;
  pending=true;
  status();
  try {
    const response=await fetch('/api/action',{method:'POST',headers:{'Content-Type':'application/json','X-Lab':'1'},
      body:JSON.stringify({action,...fields}),signal:AbortSignal.timeout(30000)});
    const result=await response.json();
    if(!response.ok || !result.ok) throw Error(result.error||'Aktion fehlgeschlagen');
    if(action==='add') {
      add.username.value='';
      add.username.placeholder='Neuer Name';
      add.username.dispatchEvent(new Event('input'));
    }
    if(action==='command') toast(fields.name+' · /obsidian '+fields.line);
    if(action==='configure') toast('Verhalten gespeichert.');
    await refresh();
    if(action==='add' && online) selectPlayer(fields.name);
  } catch(e) {toast(e.message,true);}
  finally {pending=false;status(); for(const node of $('players').children) node.disabled=!!state?.run?.running;}
}
function submit(id,callback) {
  $(id).addEventListener('submit',e=>{ e.preventDefault();callback(); });
}
add.username.addEventListener('input',()=>{
  $('hint').textContent='/obsidian duel '+(add.username.value||'<Name>')+' classic';
});
submit('add',()=>action('add',{name:add.username.value,mode:add.mode.value,autoAccept:add.autoAccept.checked}));
submit('configure',()=>action('configure',{name:selected,mode:config.mode.value,target:config.target.value,autoAccept:config.autoAccept.checked}));
$('remove').onclick=()=>action('remove',{name:selected});
$('clear').onclick=()=>{if(confirm('Alle manuellen Testspieler trennen? Laufende Duelle zählen als Aufgabe.')) action('clear');};
for(const button of document.querySelectorAll('[data-cmd]')) {
  button.onclick=()=>{
    if(button.dataset.cmd.includes('$other') && !$('other').reportValidity()) return;
    const line=button.dataset.cmd.replace('$kit',$('kit').value).replace('$other',$('other').value);
    action('command',{name:selected,line});
  };
}
submit('command',()=>action('command',{name:selected,line:$('command').elements.line.value.trim()}));
function scenarioChanged() {
  const step=run.scenario.value==='party'?4:2;
  run.count.min=run.count.step=String(step);
  run.count.value=String(Math.max(step,Math.ceil(run.count.valueAsNumber/step)*step || step));
  run.kit.disabled=run.scenario.value==='builduhc';
  if(run.kit.disabled) run.kit.value='builduhc';
}
run.scenario.onchange=scenarioChanged;
scenarioChanged();
submit('run',()=>{
  if($('start').disabled || $('start').hidden) return;
  action('start',{scenario:run.scenario.value,count:run.count.valueAsNumber,limit:run.limit.valueAsNumber,kit:run.kit.value});
});
$('stop').onclick=()=>action('stop');
$('pause').onclick=()=>{paused=!paused;$('pause').textContent=paused?'Fortsetzen':'Pausieren';log();};
$('copy').onclick=async()=>{
  try {await navigator.clipboard.writeText($('address').textContent);toast('Serveradresse kopiert.');}
  catch {toast('Serveradresse zum Kopieren markieren.',true);}
};
async function poll() {
  await refresh();
  setTimeout(poll,1000);
}
poll();
