'use strict';
const $=id=>document.getElementById(id);
const modes={fight:'Kämpfen',approach:'Annähern',passive:'Passiv'};
const automaticKits={classic:'Classic',nodebuff:'NoDebuff',combo:'Combo',builduhc:'BuildUHC',boxing:'Boxing',sumo:'Sumo',soup:'Soup',gapple:'Gapple'};
const kits={...automaticKits,bedfight:'BedFight',fireballfight:'FireballFight',pearlfight:'PearlFight',archer:'Archer',bridge:'Bridge',stickfight:'StickFight'};
const demo=['#demo','#demo-map','#demo-camera'].includes(location.hash);
let camera=false,viewDemo=location.hash==='#demo-camera';
const add=$('add').elements, config=$('configure').elements, run=$('run').elements, cmd=$('command').elements;
const modal=$('modal'), scene=$('scene'), surface=$('view');
const names=['LabNova','PixelOtter','Kira','Moos','Arin','Nox','Blaze','Ruby','Luna','Birch','Juno','Violet','Ember','Koda','Mira','Sora','Finn','Ari','Tala','Sky','Raven','Lio','Aster','Ash'];
const born=Date.now();
function example(){
  const time=(Date.now()-born)/1000;
  const players=names.map((name,i)=>{
    const pair=Math.floor(i/2),live=i<18,side=i%2?1:-1;
    const kit=Object.keys(kits)[pair%8],sumo=kit==='sumo'&&atlas.length>=8;
    const status=live?'Kampf':i<22?'Warteschlange':'Lobby';
    return {name,mode:'fight',kit:i>=22?'':kit,status,activity:live?['Angriff','Goldapfel','Verfolgt Gegner','Trank'][i%4]:status,
      team:live?side===1?1:2:0,arena:live?'A'+(pair+1):null,map:live?atlas[sumo?7:1+pair%6].name:atlas[0].name,
      opponent:live?names[i^1]:'',started:born-1000*(pair+6),hp:live?4+((i*7)%17):20,
      pos:live?[side*(2.1+Math.sin(time+pair)*.83),sumo?71:65,Math.cos(time+pair)*1.5]:[i-22,92,-17],actionAt:live?Date.now()-((Date.now()-born+i*400)%800):0,attacks:live?10+i:0};
  });
  return {players,guests:[],serverReady:false,port:25566,connected:24,metrics:{players:24,tps:19.98,mspt:3.74,memoryMiB:168},events:[{time:new Date(born),text:'Beispielansicht · Alle Daten sind fiktiv.'}]};
}
function node(tag,text,cls){
  const n=document.createElement(tag); if(text!=null)n.textContent=text;if(cls)n.className=cls;return n;
}
function options(select,entries){
  const old=select.value;
  select.replaceChildren(...Object.entries(entries).map(([v,t])=>new Option(t,v)));
  if(Object.hasOwn(entries,old))select.value=old;
}
for(const f of [add,config,run]){
  if(f.mode) options(f.mode,modes);
  const label=node('label','Simulierter Ping'),select=node('select');
  select.name='ping';
  options(select,{0:'Aus',10:'10 ms',30:'30 ms',60:'60 ms',100:'100 ms',150:'150 ms','-1':'Gemischt · 10–150 ms'});
  label.append(select);
  f[0].form.insertBefore(label,f[0].form.querySelector('button'));
}
options(run.kit,automaticKits);
options(cmd.kit,kits);
let state={connected:0,players:[],guests:[],metrics:{},events:[]},connected=false,busy=false,paused=false;
let selected='',mapIndex=0,arena='',grid=location.hash==='#demo',topView=false,zoom=1,pan={x:0,y:0},hits=[],groups=new Map();
let timer,revision=0,lastRun='',lastMatches=0;
function notice(text){
  if(modal.open) { $('error').textContent=text;return; }
  $('toast').textContent=text;$('toast').hidden=false;
  clearTimeout(timer); timer=setTimeout(()=>$('toast').hidden=true,3600);
}
function ready(){return connected && state.serverReady && !demo && !LabReplay.active;}
function controls(){
  const running=state.run?.running;
  $('connection').textContent=demo?'Beispieldaten':ready()?'Verbunden':connected?'Wartet auf Server':'Offline';
  $('connection').className=demo?'demo':ready()?'live':'';
  $('demoExit').hidden=!demo;
  $('copy').hidden=demo;
  $('addOpen').hidden=demo||!!running;
  $('runOpen').hidden=demo||!!running||location.pathname==='/tools';
  $('addOpen').disabled=$('runOpen').disabled=busy||!ready();
  $('stop').hidden=!running;$('stop').disabled=busy||!ready();
  $('clear').hidden=demo||running||!state.players.length;
  $('clear').disabled=busy||!ready();
  for(const b of modal.querySelectorAll('button:not(#close)')) b.disabled=busy||!ready()||running;
  if(state.players.length || state.metrics.players>0) $('start').disabled=true;
  if(modal.open&&!$('run').hidden)hint();
  if(LabReplay.active){
    $('connection').textContent='Replay';
    $('connection').className='demo';
    for(const id of ['copy','clear','stop','addOpen','runOpen'])$(id).hidden=true;
  }
}
const glyphs=[
'M3 4h11v10H3z M6 9h1m3 0h1M15 7h5v10H8v-2',
'M3 3l4 1 11 12-2 2L4 7zM14 18l5-5m-2 4 4 4M4 20l5-5m-6-2 6 6M14 8l4-4h3v3l-5 5',
'M3 5h18M3 11h13M3 17h8',
'M2 13h5l4-9 4 15 3-6h4',
'M12 6v6l4 2M8 2h8M21 13a9 9 0 1 1-18 0 9 9 0 0 1 18 0',
'M5 5h14v14H5zM9 9h6v6H9zM8 2v3m8-3v3M8 19v3m8-3v3M2 8h3m-3 8h3m14-8h3m-3 8h3'];
const labels=['Testspieler','Matches','In Queue','TPS','MSPT','RAM · MiB'];
const metrics=labels.map((text,i)=>{
  const box=node('div',null,'metric'),label=node('small'),strong=node('strong','–');
  label.innerHTML='<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"><path d="'+glyphs[i]+'"/></svg>';
  label.append(text);box.append(label,strong);$('metrics').append(box);return strong;
});
function report(){
  const m=state.metrics;
  [state.connected,groups.size,state.players.filter(p=>p.status==='Warteschlange').length,m.tps,m.mspt,m.memoryMiB].forEach((value,i)=>{
    metrics[i].textContent=value==null?'–':value.toLocaleString('de-DE',{maximumFractionDigits:2});
    metrics[i].className=i===3&&value!=null?(value<18?'hp':'good'):i===1?'gold':'';
  });
  $('count').textContent=groups.size;
  const r=state.run;
  $('progress').hidden=!r;
  if(r){
    const total=r.limit*r.count/(r.scenario==='party'?4:2);
    $('summary').textContent=r.rounds+' / '+total+' Matches';
    $('score').textContent=r.wins+' Siege · '+r.losses+' Niederlagen · '+r.errors+' Fehler';
    $('meter').max=total;$('meter').value=r.rounds;
    $('detail').textContent=r.detail;
    if(r.running && r.started!==lastRun){lastRun=r.started;grid=true;}
  }
  if(!paused){
    $('last').textContent=state.events.at(-1)?.text||'';
    if($('events').parentElement.open) $('events').replaceChildren(...state.events.slice(-100).reverse().map(e=>{
      const li=node('li');li.append(node('time',new Date(e.time).toLocaleTimeString('de-DE')),e.text);return li;
    }));
  }
}
function reset(){zoom=1;pan={x:0,y:0};}
function focus(index,id='',watch=false){
  camera=watch;
  grid=false;mapIndex=index;arena=id;reset();render();
}
function modelIndex(p){return Math.max(0,atlas.findIndex(m=>m.name===p?.map));}
const tiles=atlas.map((model,i)=>{
  const button=node('button'),img=new Image(),badge=node('b');
  img.src=model.iso.file;img.alt='';
  button.append(img,i?model.name:'Lobby',badge);
  button.onclick=()=>{selected='';focus(i);};
  $('maps').append(button);
  return {button,badge};
});
function current(){
  if(!mapIndex)return [...state.players,...state.guests].filter(p=>!p.arena&&p.map===atlas[0].name&&p.status!=='Zuschauer');
  return groups.get(arena)||[];
}
function paint(){
  if(grid){
    for(const card of $('matches').querySelectorAll('button')){
      const team=groups.get(card.dataset.id);
      if(team) drawMap(card.querySelector('canvas'),atlas[modelIndex(team[0])],true,team,1,{x:0,y:0},selected,paint,true);
    }
    return;
  }
  if($('sky').width!==scene.clientWidth || $('sky').height!==scene.clientHeight)sky($('sky'),scene.clientWidth,scene.clientHeight);
  $('reset').textContent=Math.round(zoom*100)+'%';
  if(FightCamera.active()){ $('reset').textContent=FightCamera.percent();return;}
  hits=drawMap(surface,atlas[mapIndex],topView,current(),zoom,pan,selected,paint);
}
function world(){
  $('grid').className=grid?'on':'';$('focus').className=grid?'':'on';
  scene.hidden=$('maps').hidden=$('angle').hidden=grid;
  $('matches').hidden=!grid;
  if(grid){
    camera=false;FightCamera.stop();$('watch').hidden=true;
    const box=$('matches');
    box.classList.toggle('dense',groups.size>8);
    box.classList.toggle('nine',groups.size===9);
    if(!groups.size){box.replaceChildren(node('p',state.run?.running?'Warte auf Paarungen …':'Zurzeit läuft kein Match.'));return;}
    const valid=new Set(groups.keys());
    for(const card of [...box.children]) if(!valid.has(card.dataset.id)) card.remove();
    for(const [id,team] of groups){
      let card=[...box.children].find(n=>n.dataset.id===id);
      const p=team.find(q=>q.status!=='Zuschauer')||team[0];
      if(!card){
        card=node('button',null,'duo');card.dataset.id=id;
        card.append(node('canvas'),node('div',null,'line'),node('div',null,'sides'));
        card.onclick=()=>{selected='';focus(modelIndex(groups.get(id)[0]),id,true);};
        box.append(card);
      }
      const elapsed=Math.max(0,Math.floor((LabReplay.now()-p.started)/1000));
      card.children[1].replaceChildren(node('strong',p.map+' · '+id),node('small',p.status==='Countdown'?'Start …':p.status==='Rundenende'?'Rundenende':(kits[p.kit]||'')+' '+elapsed+'s'));
      const sides=card.children[2];
      sides.replaceChildren();
      for(const q of team){
        const icon=head(q.name);icon.title=q.name;
        const value=node('span',q.status==='Zuschauer'?'◉':q.hp==null?'–':Math.ceil(q.hp)+'♥',q.hp!=null&&q.hp<7?'hp':'');
        const short=q.name.replace(/^Lab[0-9]{8}_/,'Lab ');
        if(team.length<=2) value.prepend(node('b',short));
        value.prepend(icon);
        sides.append(value);
      }
      card.title=team.map(q=>q.name).join(' · ');
    }
  } else {
    const ids=[];
    tiles.forEach(({button,badge},i)=>{
      button.classList.toggle('on',i===mapIndex);
      const list=[...groups].filter(([,ps])=>modelIndex(ps[0])===i);
      badge.textContent=list.length;badge.hidden=!list.length;
      if(i===mapIndex)ids.push(...list.map(([id])=>id));
    });
    if(!ids.includes(arena)) arena=ids[0]||'';
    $('matchPicker').hidden=ids.length<2;
    if($('instance').dataset.list!==ids.join(',')){
      options($('instance'),Object.fromEntries(ids.map(id=>[id,'Match '+id])));
      $('instance').dataset.list=ids.join(',');
    }
    $('instance').value=arena;
    const team=current();
    $('mapTitle').textContent=atlas[mapIndex].name;
    $('subtitle').textContent=!mapIndex?'Lobby · '+team.length+' Spieler':!arena?'Kartenvorschau':arena+' · '+(kits[team[0]?.kit]||'')+' · '+team.length+' Spieler';
    if(!arena)camera=false;
    if(camera) {
      try {camera=FightCamera.start(mapIndex,arena,team);}
      catch(e){camera=false;console.warn(e);}
      if(!camera)notice('Kamera benötigt WebGL. Kartenansicht bleibt verfügbar.');
    }
    if(!camera)FightCamera.stop();
    $('watch').hidden=!arena;
    $('watch').classList.toggle('on',camera);
    $('watch').textContent=camera?'Karte':'◉ Kamera';
    $('stage').hidden=$('camBar').hidden=!camera;
    $('angle').hidden=camera;
    scene.classList.toggle('cinema',camera);
    scene.classList.toggle('flat',topView&&!camera);
    $('angle').textContent=topView?'3D-Ansicht':'Draufsicht';
  }
  paint();
}
function person(name){return [...state.players,...state.guests].find(p=>p.name===name);}
function choose(name){
  const p=person(name);
  if(!p)return;
  selected=p.name;
  focus(modelIndex(p),p.arena,camera);
}
function details(p){
  const box=node('div'),line=node('div',null,'line'),info=node('div');
  info.append(node('strong',p.name),node('small',[p.activity,kits[p.kit],p.arena].filter(Boolean).join(' · ')));
  line.append(head(p.name),info);
  if(p.hp!=null) line.append(node('strong',Math.ceil(p.hp)+' ♥','hp'));
  box.append(line);
  if(p.pos) box.append(node('small','XYZ  '+p.pos.map(Math.round).join(' / ')+'  ·  '+(p.external?'Java-Client':p.attacks+' Angriffe')));
  if(!p.external)box.append(node('small','Ping '+(p.ping||0)+' ms · Reichweite '+(p.reach==null?'–':p.reach.toFixed(2)+' Blöcke')));
  return box;
}
function roster(){
  const list=$('players'),rows=[...state.players,...state.guests];
  $('rosterCount').textContent=rows.length;
  $('filters').hidden=rows.length<5;
  $('empty').hidden=!!rows.length;
  const query=$('filters').hidden?'':$('search').value.toLowerCase(),status=$('filters').hidden?'':$('filter').value;
  const existing=new Map([...list.children].map(c=>[c.dataset.name,c]));
  let shown=0;
  for(const p of rows){
    if(!p.name.toLowerCase().includes(query)||(status && status!==p.status))continue;
    shown++;
    let row=existing.get(p.name);
    if(!row){
      row=node('button',null,'person');row.dataset.name=p.name;
      const text=node('span');text.append(node('strong',p.name),node('small'));
      row.append(head(p.name),text,node('span',null,'push'));
      row.onclick=()=>choose(p.name);
      list.append(row);
    }
    existing.delete(p.name);
    row.classList.toggle('chosen',p.name===selected);
    row.querySelector('small').textContent=[p.activity,p.arena?p.map:kits[p.kit],p.arena].filter(Boolean).join(' · ');
    const end=row.lastChild;
    end.textContent=p.hp==null?'Java':p.arena?Math.ceil(p.hp)+' ♥':p.status==='Warteschlange'?'Queue':'●';
    end.className='push '+(p.arena?'hp':p.status==='Warteschlange'?'gold':'good');
  }
  for(const r of existing.values())r.remove();
  if(!shown&&rows.length)list.append(node('p','Keine Treffer.','quiet'));
  const p=person(selected),ins=$('inspector');
  ins.hidden=!p;
  if(!p) {selected='';return;}
  if(ins.dataset.subject===p.name && ins.firstChild){ins.firstChild.replaceWith(details(p));const ctrl=ins.querySelector('.link');if(ctrl)ctrl.disabled=!ready()||busy;return;}
  ins.dataset.subject=p.name;ins.replaceChildren(details(p));
  if(!demo&&!LabReplay.active&&!p.external&&!state.run?.running){
    const b=node('button','Spieler steuern →','link');b.disabled=!ready()||busy;
    b.onclick=()=>openControls(p);ins.append(b);
  }
  const deselect=node('button','Schließen','quiet');
  deselect.onclick=()=>{selected='';render();};ins.append(deselect);
}
function render(){
  groups=new Map();
  for(const p of [...state.players,...state.guests]) if(p.arena){
    if(!groups.has(p.arena)) groups.set(p.arena,[]);
    groups.get(p.arena).push(p);
  }
  const p=person(selected);
  if(p && !grid && (modelIndex(p)!==mapIndex || (p.arena||'')!==arena)){
    mapIndex=modelIndex(p);arena=p.arena||'';reset();
  }
  if(!selected&&!lastMatches&&groups.size&&!grid&&!demo) {
    grid=groups.size>1;
    const first=groups.values().next().value[0];mapIndex=modelIndex(first);arena=first.arena;reset();
  }
  if(viewDemo&&groups.size){viewDemo=false;mapIndex=1;arena='A1';camera=true;}
  lastMatches=groups.size;
  if(modal.open&&!$('control').hidden){
    if(!p||p.external||state.run?.running)modal.close();else playerMenu(p);
  }
  controls();report();roster();world();
}
$('watch').onclick=()=>{camera=!camera;reset();world();};
$('tracking').onchange=e=>FightCamera.follow(e.target.value);
$('grid').onclick=()=>{grid=true;render();};
$('focus').onclick=()=>{grid=false;render();};
$('angle').onclick=()=>{topView=!topView;reset();paint();world();};
$('instance').onchange=e=>{selected='';focus(mapIndex,e.target.value,camera);};
$('plus').onclick=()=>{if(camera)FightCamera.zoomBy(.8);else zoom=Math.min(3,zoom+.25);paint();};
$('minus').onclick=()=>{if(camera)FightCamera.zoomBy(1.25);else zoom=Math.max(.5,zoom-.25);paint();};
$('reset').onclick=()=>{reset();FightCamera.zoomBy(0);paint();};
$('full').onclick=async()=>{
  try{if(document.fullscreenElement) await document.exitFullscreen();else await scene.parentElement.requestFullscreen();}
  catch{notice('Vollbild ist hier nicht verfügbar.');}
};
let drag;
function marker(e){
  const b=surface.getBoundingClientRect();
  return hits.find(h=>Math.hypot(e.clientX-b.left-h.u,e.clientY-b.top-h.v)<h.size*.7);
}
surface.onpointerdown=e=>{
  surface.setPointerCapture(e.pointerId);
  drag={x:e.clientX,y:e.clientY,lastX:e.clientX,lastY:e.clientY,old:pan};
};
surface.onpointermove=e=>{
  const hit=marker(e);
  surface.title=hit?.name||'Karte ziehen';
  if(!drag)return;
  if(camera){
    FightCamera.turn(e.clientX-drag.lastX,e.clientY-drag.lastY);
    drag.lastX=e.clientX;drag.lastY=e.clientY;return;
  }
  const x=drag.old.x+e.clientX-drag.x,y=drag.old.y+e.clientY-drag.y;
  pan={x:Math.max(-surface.clientWidth,Math.min(surface.clientWidth,x)),y:Math.max(-surface.clientHeight,Math.min(surface.clientHeight,y))};
  paint();
};
surface.onpointerup=e=>{
  if(drag&&Math.hypot(e.clientX-drag.x,e.clientY-drag.y)<5)choose(marker(e)?.name);
  drag=null;
};
surface.addEventListener('wheel',e=>{
  if(!camera)return;
  e.preventDefault();FightCamera.zoomBy(e.deltaY>0?1.12:.89);paint();
},{passive:false});
surface.onpointercancel=()=>{drag=null;};
new ResizeObserver(paint).observe(scene.parentElement);
$('search').oninput=$('filter').onchange=roster;
$('faces').append(...['Kai','Iris','Moss'].map(head));
$('example').onclick=()=>location.hash='demo';
$('demoExit').onclick=()=>location.hash='';
window.onhashchange=()=>location.reload();
$('pause').onclick=()=>{paused=!paused;$('pause').textContent=paused?'Fortsetzen':'Pausieren';report();};
$('events').parentElement.ontoggle=report;
$('copy').onclick=async()=>{
  try{await navigator.clipboard.writeText('127.0.0.1:25566');notice('Serveradresse kopiert.');}
  catch{notice('Minecraft · 127.0.0.1:25566');}
};
function openPanel(id,title){
  for(const key of ['add','control','run']) $(key).hidden=key!==id;
  $('title').textContent=title;$('error').textContent='';
  controls();modal.showModal();
}
$('close').onclick=()=>modal.close();
add.username.oninput=()=>$('avatar').replaceChildren(head(add.username.value));
$('addOpen').onclick=()=>{
  for(let i=0;i<33;i++){
    const name=i?'LabNova'+i:'LabNova';
    if(!person(name)){add.username.value=name;break;}
  }
  add.username.oninput();openPanel('add','Spieler hinzufügen');
};
function scenario(){
  const party=run.scenario.value==='party',build=run.scenario.value==='builduhc',step=party?4:2;
  run.count.min=run.count.step=String(step);
  run.count.value=String(Math.max(step,Math.ceil(run.count.valueAsNumber/step)*step||step));
  $('kitLabel').hidden=build;
  $('kitLabel').firstChild.textContent=run.scenario.value==='rotation'?'Startkit':'Kit';
  hint();
}
function hint(){
  $('scenarioHint').textContent=state.players.length||state.metrics.players>0?
    'Vor dem Start alle Testspieler trennen und die Testinstanz verlassen.':{
      rotation:'Wechselt das Kit nach jeder Runde. '+run.kit.options.length+' Runden decken alle verfügbaren Kits ab.',
      ranked:'Prüft die Elo beider Gegner nach jeder Begegnung.',
      party:'Je vier Spieler bilden zwei Teams. Geprüft werden Paarung und Ergebnis.',
      disconnect:'Prüft Aufgabe, Wiederanmeldung und Inventar.',
      builduhc:'Prüft Blockplatzierung. Für den Arena-Reset mindestens zwei Runden wählen.'
    }[run.scenario.value];
}
$('runOpen').onclick=()=>{
  const enabled=state.autoKits||Object.keys(automaticKits);
  options(run.kit,Object.fromEntries(enabled.map(k=>[k,kits[k]||k])));
  if(!run.limit.dataset.edited)run.limit.value=String(enabled.length);
  scenario();openPanel('run','Testserie planen');
};
run.limit.oninput=()=>{run.limit.dataset.edited='1';};
run.scenario.onchange=scenario;
function playerMenu(p){
  $('identity').replaceChildren(details(p));
  if(cmd.act.dataset.status===p.status)return;
  cmd.act.dataset.status=p.status;
  const menu=p.status==='Lobby'?{
    queue:'Unranked beitreten',ranked:'Ranked beitreten',duel:'Herausfordern',accept:'Duell annehmen',deny:'Duell ablehnen',rematch:'Revanche',
    'party invite':'In Party einladen','party accept':'Party beitreten','party leave':'Party verlassen',spectate:'Zuschauen',leave:'Anfrage zurückziehen'
  }:{leave:p.status==='Warteschlange'?'Queue verlassen':p.status==='Zuschauer'?'Zuschauen beenden':'Aufgeben'};
  options(cmd.act,{...menu,custom:'Weiterer Practice-Befehl'});
  cmd.act.selectedIndex=0;
  fields();
}
function fields(){
  const act=cmd.act.value;
  for(const [label,field,enabled] of [['otherLabel',cmd.other,['duel','party invite','spectate'].includes(act)],
    ['choice',cmd.kit,['queue','ranked','duel'].includes(act)],['lineLabel',cmd.line,act==='custom']]){
    $(label).hidden=field.disabled=!enabled;field.required=enabled;
  }
}
cmd.act.onchange=fields;
function openControls(p){
  config.ping.value=String(p.ping??0);config.mode.value=p.mode;config.target.value=p.target||'';config.autoAccept.checked=p.autoAccept;
  $('settings').open=false;cmd.act.dataset.status='';cmd.other.value=cmd.line.value='';
  playerMenu(p);openPanel('control','Spieler steuern');
}
async function refresh(){
  if(LabReplay.active)return;
  if(demo){state=example();LabReplay.observe(state);render();return;}
  const id=++revision;
  try {
    const response=await fetch('/api/state',{cache:'no-store',headers:{'X-Lab':'1'},signal:AbortSignal.timeout(3500)});
    if(!response.ok)throw Error('offline');
    const data=await response.json();
    if(id!==revision)return;
    state=data;connected=true;LabReplay.observe(state);render();
  } catch(e){if(id===revision){connected=false;controls();console.warn(e);}}
}
async function action(action,fields={}){
  if(!ready()||busy)return;
  busy=true;controls();
  try{
    const response=await fetch('/api/action',{method:'POST',headers:{'X-Lab':'1','Content-Type':'application/json'},
      body:JSON.stringify({action,...fields}),signal:AbortSignal.timeout(34000)});
    const result=await response.json();
    if(!result.ok)throw Error(result.error||'Aktion fehlgeschlagen');
    modal.close();
    if(action==='add')selected=fields.name;
    await refresh();
    if(action==='add'&&person(selected)&&!LabReplay.active)openControls(person(selected));
    if(action==='command')notice('/obsidian '+fields.line);
  }catch(e){notice(e.message);}
  finally{busy=false;controls();roster();}
}
function submit(id,fn){$(id).onsubmit=e=>{e.preventDefault();fn();};}
submit('add',()=>action('add',{name:add.username.value,mode:add.mode.value,ping:+add.ping.value,autoAccept:add.autoAccept.checked}));
submit('run',()=>action('start',{scenario:run.scenario.value,ping:+run.ping.value,count:+run.count.value,limit:+run.limit.value,kit:run.kit.value}));
submit('configure',()=>action('configure',{name:selected,mode:config.mode.value,ping:+config.ping.value,target:config.target.value,autoAccept:config.autoAccept.checked}));
submit('command',()=>action('command',{name:selected,line:cmd.act.value==='custom'?cmd.line.value:
  [cmd.act.value,cmd.other.disabled?'':cmd.other.value,cmd.kit.disabled?'':cmd.kit.value].filter(Boolean).join(' ')}));
$('remove').onclick=()=>action('remove',{name:selected});
$('clear').onclick=()=>{if(confirm('Alle Testspieler trennen? Laufende Duelle zählen als Aufgabe.'))action('clear');};
$('stop').onclick=()=>action('stop');
async function poll(){
  if(!document.hidden)await refresh();
  setTimeout(poll,document.hidden?1500:camera||LabReplay.recording?100:groups.size?400:1000);
}
LabReplay.init({
  notify:notice,
  state:()=>state,
  canPlay:()=>!busy&&!state.run?.running&&!modal.open,
  display(frame,resetView){
    if(resetView){
      revision++;lastMatches=0;lastRun='';selected='';$('inspector').replaceChildren();$('inspector').dataset.subject='';
      grid=false;mapIndex=0;arena='';reset();FightCamera.stop();
      const p=frame.players.find(p=>p.arena);
      if(p){mapIndex=modelIndex(p);arena=p.arena;grid=false;}
      lastMatches=p?1:0;lastRun=frame.run?.started;
    }
    state=frame;render();
  },
  leave(){refresh();}
});
render();poll();
