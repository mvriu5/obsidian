'use strict';
// Capture the same snapshots used by the dashboard. Playback never posts commands.
window.LabReplay=(()=>{
  const el=id=>document.getElementById(id);
  const maxBytes=24*1024*1024, format='obsidian-lab-1';
  const profiles=[['tps','TPS','#69e8ad'],['mspt','MSPT','#bc9aff'],['memoryMiB','RAM · MiB','#ffce81']];
  let app,frames=[],recording=false,active=false,playing=false,bytes=0,index=0,cursor=0;
  let previous=0,request,live,history=[],lastSample=0;
  function clock(){return active?cursor:Date.now();}
  function time(ms){return (ms/1000).toFixed(1).replace('.',',')+' s';}
  function update(){
    el('record').textContent=recording?'■ Beenden':'● Aufnahme';
    el('record').classList.toggle('danger',recording);
    el('record').hidden=active;
    el('openClip').disabled=recording||active;
    el('replay').disabled=recording||!frames.length;
    el('saveClip').disabled=recording||!frames.length;
    el('replay').textContent=active?'Zurück zu Live':'Replay';
    for(const id of ['seek','playback','speed','backFrame','nextFrame']) el(id).hidden=!active;
    el('playback').textContent=playing?'Ⅱ':'▶';
    el('playback').title=playing?'Pause':'Abspielen';
    el('seek').max=Math.max(0,frames.length-1);
    el('seek').value=index;
    el('stamp').textContent=frames.length?(active?time(cursor-frames[0].at)+' / ':'')+time(frames.at(-1).at-frames[0].at):'';
    document.querySelector('h1').textContent=active?'Wiederholung':'Live-Übersicht';
  }
  function stop(){
    playing=false;
    cancelAnimationFrame(request);
    update();
  }
  function show(i,reset=false){
    index=i;
    const frame=frames[index];
    app.display(frame.data,reset);
    charts(frames.slice(Math.max(0,i-119),i+1).map(f=>f.data.metrics),[]);
    update();
  }
  function seek(i){
    stop();
    i=Math.max(0,Math.min(frames.length-1,i));
    cursor=frames[i].at;
    show(i);
  }
  function tick(now){
    if(!playing)return;
    cursor=Math.min(frames.at(-1).at,cursor+(now-previous)*Number(el('speed').value));
    previous=now;
    let i=index;
    while(i+1<frames.length&&frames[i+1].at<=cursor)i++;
    if(i!==index)show(i);
    if(cursor>=frames.at(-1).at)stop();
    else request=requestAnimationFrame(tick);
  }
  function enter(){
    if(!app.canPlay())return app.notify('Bitte erst die laufende Serie beenden.');
    live=app.state();active=true;
    cursor=frames[0].at;
    show(0,true);
  }
  function leave(){
    stop();active=false;
    update();app.display(live,true);app.leave();
    charts(history,live.reports||[]);
  }
  function observe(state){
    const at=Date.now();
    if(at-lastSample>900){
      history.push(state.metrics);
      if(history.length>120)history.shift();
      lastSample=at;
    }
    charts(history,state.reports||[]);
    if(!recording)return;
    const data={connected:state.connected,players:state.players,guests:state.guests,
      run:state.run,metrics:state.metrics,events:state.events.slice(-10)};
    const frame={at:Math.max(at,(frames.at(-1)?.at||0)+1),data};
    bytes+=new Blob([JSON.stringify(frame)]).size+1;
    if(bytes>maxBytes-1024 || frames.length>=2400){
      recording=false;
      app.notify('Aufnahmelimit erreicht. Du kannst den Clip jetzt exportieren.');
    }else frames.push(frame);
    update();
  }
  function check(ok){if(!ok)throw Error('Ungültige Replay-Datei.');}
  const numeric=n=>Number.isFinite(n)&&Math.abs(n)<1e14;
  function vector(v,n){check(Array.isArray(v)&&v.length===n&&v.every(numeric));}
  function validate(file){
    check(file?.format===format&&Array.isArray(file.frames)&&file.frames.length>0&&file.frames.length<=2400);
    let at=0;
    for(const f of file.frames){
      check(numeric(f.at)&&f.at>at);
      at=f.at;
      const d=f.data;
      check(Array.isArray(d.players)&&Array.isArray(d.guests)&&d.players.length+d.guests.length<=512&&numeric(d.connected));
      for(const row of [...d.players,...d.guests]){
        check(typeof row.name==='string'&&/^[a-zA-Z0-9_]{1,16}$/.test(row.name));
        for(const [key,value] of Object.entries(row)){
          if(value==null)continue;
          if(key==='blocks'){
            check(Array.isArray(value)&&value.length<=2048);
            for(const b of value)vector(b,4);
          }else if(['pos','impulse','velocity','hitbox'].includes(key))vector(value,key==='hitbox'?2:3);
          else if(['reach','hp','yaw','pitch','eyeHeight','started','team','actionAt','attacks','ping'].includes(key))check(numeric(value));
          else check(typeof value==='string'||typeof value==='boolean'||numeric(value));
        }
        check(row.arena==null||typeof row.arena==='string');
      }
      check(d.metrics&&profiles.every(([key])=>d.metrics[key]==null||numeric(d.metrics[key])));
      check(Array.isArray(d.events)&&d.events.length<=10&&d.events.every(e=>typeof e.text==='string'&&typeof e.time==='string'));
      if(d.run)check(['count','limit','rounds','wins','losses','errors'].every(k=>numeric(d.run[k]))&&typeof d.run.detail==='string');
    }
    return file.frames;
  }
  function save(data,name){
    const a=document.createElement('a');
    a.href=URL.createObjectURL(new Blob([JSON.stringify(data)],{type:'application/json'}));
    a.download='obsidian-'+name+'-'+Date.now()+'.json';
    a.click();setTimeout(()=>URL.revokeObjectURL(a.href),30000);
  }
  function charts(samples,reports){
    el('reportCount').textContent=reports.length?' · '+reports.length+' Fehlerberichte':'';
    if(!el('statsPanel').open)return;
    const charts=el('graphs');
    for(const [i,[key,label,color]] of profiles.entries()){
      const values=samples.map(m=>m[key]).filter(Number.isFinite);
      const chart=charts.children[i];
      chart.querySelector('small').textContent=label+' · '+(values.at(-1)?.toFixed(2)??'–');
      const c=chart.querySelector('canvas'),ctx=c.getContext('2d');
      ctx.clearRect(0,0,c.width,c.height);
      const scale=68/Math.max(1,...values);
      ctx.beginPath();ctx.strokeStyle=color;ctx.lineWidth=2;
      values.forEach((v,j)=>ctx.lineTo(1+377*j/Math.max(1,values.length-1),73-v*scale));
      ctx.stroke();
    }
    el('errors').replaceChildren(...reports.map(r=>{
      const line=document.createElement('div'),b=document.createElement('button');
      line.className='line';line.append(new Date(r.time).toLocaleTimeString('de-DE')+' · '+r.scenario+' · '+r.reason);
      b.textContent='Bericht exportieren';b.className='push';
      b.onclick=()=>save(r,'fehler');
      line.append(b);return line;
    }));
  }
  function init(callbacks){
    app=callbacks;
    for(const _ of profiles){
      const chart=document.createElement('div'),c=document.createElement('canvas');
      c.width=380;c.height=76;
      chart.append(document.createElement('small'),c);el('graphs').append(chart);
    }
    el('statsPanel').ontoggle=()=>{
      if(active)charts(frames.slice(Math.max(0,index-119),index+1).map(f=>f.data.metrics),[]);
      else charts(history,app.state().reports||[]);
    };
    el('record').onclick=()=>{
      if(recording){recording=false;update();return;}
      if(frames.length&&!confirm('Bisherigen Clip durch eine neue Aufnahme ersetzen?'))return;
      recording=true;frames=[];bytes=0;observe(app.state());
    };
    el('replay').onclick=()=>active?leave():enter();
    el('playback').onclick=()=>{
      if(playing)return stop();
      if(index===frames.length-1)seek(0);
      previous=performance.now();playing=true;update();request=requestAnimationFrame(tick);
    };
    el('seek').oninput=e=>seek(e.target.valueAsNumber);
    el('backFrame').onclick=()=>seek(index-1);
    el('nextFrame').onclick=()=>seek(index+1);
    el('saveClip').onclick=()=>save({format,frames},'replay');
    el('openClip').onclick=()=>el('clipFile').click();
    el('clipFile').onchange=async e=>{
      const file=e.target.files[0];e.target.value='';
      if(!file)return;
      try{
        if(file.size>maxBytes)throw Error('Maximal 24 MiB pro Replay.');
        const decoded=validate(JSON.parse(await file.text()));
        if(active||recording||!app.canPlay())return app.notify('Bitte zuerst die Aufnahme oder Serie beenden.');
        if(frames.length&&!confirm('Bisherigen Clip ersetzen?'))return;
        frames=decoded;enter();
      }catch(err){app.notify(err.message);}
    };
    update();
  }
  return {init,observe,now:clock,get active(){return active;},get recording(){return recording;}};
})();
