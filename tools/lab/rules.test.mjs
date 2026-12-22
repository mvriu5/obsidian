// Static fixtures only. No listener, game process, timers or test player.
import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {plan,command,config,update,resolvePing,lineup,skills,styles} from './rules.mjs';
import {lobbyReady,verifyGroup,verifyScore} from './scenarios.mjs';
import {settings} from './sandbox.mjs';
import {handler} from './main.mjs';
import {Lab} from './lab.mjs';

test('practice-only command grammar and name limits',()=>{
  assert.equal(command('/obsidian duel Marius classic'),'duel Marius classic');
  for(const s of ['duel Alex','duel accept Steve','duel deny Steve','accept','accept Alex','deny Alex'])
    assert.equal(command('/'+s),s);
  for(const s of ['//accept','/duel accept a','/duel deny Steve classic','/duel Max accept','/stop'])
    assert.throws(()=>command(s));
  for(const s of ['party 2v2 nodebuff','accept Steve','party accept Alex','ranked combo','vote Ember','rematch'])
    assert.equal(command(s),s);
  for(const s of ['stop','give Alex stone','queue classic\nstop','queue bot','party invite a','duel','whitelist on'])
    assert.throws(()=>command(s));
  assert.throws(()=>config({name:'invalid space'}));
});
test('limits and room size',()=>{
  const base={scenario:'party',count:4,limit:10,kit:'combo'};
  assert.deepEqual(plan(base),base);
  for(const opts of [{count:2},{count:52},{limit:0},{limit:101},{limit:1.5},{kit:'other'}])
    assert.throws(()=>plan({...base,...opts}));
  assert.equal(plan({...base,scenario:'builduhc'}).kit,'builduhc');
});
test('only system invitations can trigger auto accept',()=>{
  const p={autoAccept:true,status:'Lobby'};
  const msg=text=>update(p,{type:'chat',text});
  assert.equal(msg('<Alex> Steve fordert dich heraus (classic).'),undefined);
  assert.equal(msg('Steve fordert dich heraus (classic). /obsidian accept Steve'),'accept Steve');
  assert.equal(msg('Alex lädt dich in die Party ein. /obsidian party accept (30s)'),'party accept Alex');
  msg('classic gegen Alex auf Oasis. Start in 3...');
  assert.equal(p.status,'Countdown');
  assert.equal(p.opponent,'Alex');
  assert.equal(msg('Steve fordert dich heraus (classic).'),undefined);
  msg('Los!');
  assert.equal(p.status,'Kampf');
  msg('3 Treffer | 12.5 Schaden | +16 Elo');
  update(p,{type:'teleport',pos:[0.5,92,-17.5]});
  msg('Du hast gewonnen!');
  assert.deepEqual([p.status,p.delta,p.result],['Lobby',16,'win']);
});
test('finish holds the arena until the lobby transfer',()=>{
  const p={status:'Kampf',kit:'classic'};
  update(p,{type:'chat',text:'Du hast gewonnen!'});
  assert.equal(p.status,'Rundenende');
  update(p,{type:'teleport',pos:[0.5,92,-17.5]});
  assert.equal(p.status,'Lobby');
  for(const map of ['Sakura','Reef','Eclipse']) assert.equal(command('vote '+map),'vote '+map);
});
test('isolation, team and Elo checks reject inconsistent observations',()=>{
  const rows=[1,2,3,4].map(id=>({name:'Lab'+id,kit:'classic',team:id<3?1:2,map:'Oasis',
    result:id<3?'win':'loss',client:{id,slots:{36:{item:1068}},peers:new Set([1,2,3,4].filter(i=>i!==id))}}));
  verifyGroup(rows,'classic');
  verifyScore(rows,false);
  rows[0].client.peers.add(9);
  assert.throws(()=>verifyGroup(rows,'classic'));
  const score=[{result:'win',delta:16},{result:'loss',delta:-16}];
  verifyScore(score,true);
  assert.throws(()=>verifyScore(score,false));
  score[0].delta=17;
  assert.throws(()=>verifyScore(score,true));
});
test('isolated config and empty dashboard on import',()=>{
  const cfg=settings(25566);
  assert.match(cfg,/bind="127.0.0.1"/);
  assert.match(cfg,/local_admin=false/);
  const state=new Lab({ready:false,port:25566}).state();
  assert.equal(state.connected,0);
  assert.equal(state.run,null);
});
test('dashboard rejects foreign origins and hosts without using any sockets',async()=>{
  const handle=handler({state:()=>({ready:true})});
  const headers={host:'127.0.0.1:8765','x-lab':'1'};
  for(const [extra,status] of [[{},200],[{origin:'https://example.org'},403],[{host:'example.org'},403],[{'x-lab':'0'},403]]) {
    let code;
    await handle({headers:{...headers,...extra},url:'/api/state',method:'GET'},
      {writeHead:s=>{code=s;},end(){}});
    assert.equal(code,status);
  }
});
test('dashboard player actions stay within Practice commands',async()=>{
  const ui=await readFile(new URL('../../dashboard/src/Studio.jsx',import.meta.url),'utf8');
  assert.ok(!ui.includes('target="_blank"'));
  for(const line of ['queue classic','ranked sumo','duel Alex classic','party invite Alex','party accept','party leave','accept','deny','spectate Alex','rematch','leave']) command(line);
});


test('occupied instance blocks automation before any connection',async()=>{
  const lab=new Lab({ready:true,population:async()=>1});
  let attempts=0;
  lab.add=async()=>{attempts++;throw Error('Network disabled in fixtures');};
  await lab.action({action:'start',scenario:'ranked',count:2,limit:1,kit:'classic'});
  await lab.task;
  assert.equal(attempts,0);
  assert.equal(lab.run.running,false);
  assert.match(lab.run.detail,/trennen/);
});

test('latency profiles and expanded kit grammar',()=>{
  assert.deepEqual(Array.from({length:6},(_,i)=>resolvePing(-1,i)),[10,30,60,100,150,10]);
  for(const ping of [1,9,151,'10',Infinity,NaN,null]) assert.throws(()=>config({name:'Tester',ping}));
  for(const kit of ['sumo','soup','boxing','gapple','bedfight','archer','fireballfight','pearlfight','bridge','stickfight']) assert.equal(command('queue '+kit),'queue '+kit);
  assert.equal(command('vote Dohyo'),'vote Dohyo');
});

test('Sumo checks the arena floor and empty inventory',()=>{
  const rows=[1,2].map(n=>({name:'P'+n,opponent:'P'+(3-n),kit:'sumo',map:'Dohyo',
    client:{pos:[0,71,0],id:n,slots:[{count:0}],peers:new Set([3-n])}}));
  verifyGroup(rows,'sumo');
  rows[0].client.pos[1]=65;
  assert.throws(()=>verifyGroup(rows,'sumo'));
});

test('diagnostic snapshots are detached and limited to ten',()=>{
  const server={metrics:{tps:20}};
  const lab=new Lab(server);
  for(let i=0;i<12;i++) lab.report('Timeout '+i);
  server.metrics.tps=0;
  assert.equal(lab.reports.length,10);
  assert.equal(lab.reports[0].reason,'Timeout 11');
  assert.equal(lab.reports.at(-1).metrics.tps,20);
});

test('Lab waits for lobby controls even after the Practice compass was renamed',()=>{
  const slots=Array.from({length:46},()=>({item:0,count:0}));
  const p={status:'Lobby',client:{slots}};
  assert.equal(lobbyReady(p),false);
  slots[40]={name:'§bZuschauen',count:1,item:1};
  slots[36]={name:'§bUnranked',count:1,item:1068};
  assert.equal(lobbyReady(p),false);
  slots[37]={name:'§6Ranked',count:1,item:1073};
  assert.equal(lobbyReady(p),true);
  p.status='Kampf';
  assert.equal(lobbyReady(p),false);
  p.status='Lobby';
  slots[43]={...slots[37],name:'Andere Sprache'};
  slots[37]={item:0,count:0};
  assert.equal(lobbyReady(p),true);
});

test('a quick restart waits for the previous sockets to leave before joining',async()=>{
  const counts=[2,0];
  const lab=new Lab({ready:true,population:async()=>counts.shift()});
  let attempts=0;
  lab.add=async()=>{attempts++;throw Error('Fixture reached join');};
  await lab.action({action:'start',scenario:'rotation',count:2,limit:1,kit:'classic'});
  await lab.task;
  assert.equal(attempts,1);
  assert.equal(counts.length,0);
  assert.match(lab.run.detail,/Fixture reached join/);
});

test('skill selection is validated and mixed lineups differ within a pair',()=>{
  const base={scenario:'rotation',count:50,limit:1,kit:'classic'};
  assert.equal(plan({...base,skill:'mixed'}).skill,'mixed');
  assert.throws(()=>plan({...base,skill:'pro'}));
  assert.throws(()=>config({name:'Tester',style:'fly'}));
  assert.deepEqual(lineup(undefined,3),{});
  const rows=Array.from({length:50},(_,i)=>lineup('mixed',i));
  for(let i=0;i<50;i+=2) assert.notDeepEqual(rows[i],rows[i+1]);
  assert.deepEqual(new Set(rows.map(r=>r.skill)),new Set(skills));
  assert.deepEqual(new Set(rows.map(r=>r.style)),new Set(styles));
  assert.equal(new Set(rows.map(r=>r.skill+r.style)).size,12);
});
