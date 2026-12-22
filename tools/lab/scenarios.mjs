import {setTimeout as delay} from 'node:timers/promises';
import {check, kits, lineup, resolvePing} from './rules.mjs';
import {vi, floats} from './client.mjs';

const primary={classic:1068,bridge:1068,bedfight:1058,fireballfight:1058,archer:1031,stickfight:1083};
// Wait for the projected queue controls, independent of translations and colors.
// The first inventory snapshot can still be empty while joining the lobby.
export function lobbyReady(p) {
  const hotbar=p.client.slots.slice(36,45);
  return p.status==='Lobby' && [1068,1073].every(item=>
    hotbar.some(slot=>slot.item===item && slot.count===1));
}
export const inventory = p => JSON.stringify(p.client.slots);
export function verifyGroup(group,kit) {
  const size=group.length;
  for (const p of group) {
    check(p.kit===kit && p.map===group[0].map,'Falsches Kit oder falsche Karte.');
    check(group.every(q=>q===p || p.client.peers.has(q.client.id)), 'Mitspieler fehlt.');
    check(p.client.peers.size===size-1, 'Fremder Spieler in der Arena.');
    if (size===2) check(p.opponent===group.find(q=>q!==p).name, 'Falscher Gegner.');
    const slots=p.client.slots;
    if(kit==='sumo') {
      check(slots.every(s=>!s.count) && p.map==='Dohyo' && p.client.pos[1]===71,'Sumo-Start ungültig.');
    } else {
      check(slots[36]?.item===(primary[kit]??1073),p.name+' hat keine passende Ausrüstung.');
      if(kit==='stickfight') check(p.map==='Dohyo' && p.client.pos[1]===71,'StickFight-Start ungültig.');
      if(kit==='fireballfight') check(slots[41]?.item===1394 && slots[41]?.count===4,'Feuerkugeln fehlen.');
      if(kit==='soup') check(slots[37]?.item===1084,'Suppe fehlt.');
      if(kit==='gapple') check(slots[37]?.item===1123 && slots[37]?.count===64,'Goldäpfel fehlen.');
    }
  }
  if (size===4) {
    check(group[0].team && group[0].team===group[1].team && group[2].team===group[3].team &&
      group[0].team!==group[2].team,'Falsche Teamaufteilung.');
  }
}

export function verifyScore(group,ranked) {
  check(group.filter(p=>p.result==='win').length===group.length/2 &&
    group.filter(p=>p.result==='loss').length===group.length/2,'Ergebnis unvollständig.');
  if (group.length===4) {
    check(group[0].result===group[1].result && group[2].result===group[3].result,'Teamwertung inkonsistent.');
  } else {
    const winner=group.find(p=>p.result==='win'), loser=group.find(p=>p.result==='loss');
    check(Number.isInteger(winner.delta) && winner.delta===-loser.delta &&
      (ranked?winner.delta>0:winner.delta===0),'Elo-Änderung inkonsistent.');
  }
}

export async function automate(lab,run,signal) {
  const {scenario,count,limit}=run;
  const party=scenario==='party', ranked=scenario==='ranked';
  const size=party?4:2;
  const sleep=ms=>delay(ms,undefined,{signal});
  async function wait(ok,why,ms=12000) {
    const end=Date.now()+ms;
    for (;;) {
      signal.throwIfAborted();
      if (ok()) return;
      check(Date.now()<end,'Zeitlimit · '+why);
      await sleep(50);
    }
  }
  const roster=[];
  const join=async (name,ping=resolvePing(run.ping,roster.length),index=roster.length)=>{
    const p=await lab.add({name,mode:'passive',ping,...lineup(run.skill,index)},signal);
    await wait(()=>lobbyReady(p),name+' Lobby');
    p.original=inventory(p);
    return p;
  };
  const id=run.started.replace(/\D/g,'').slice(-8);
  for(let i=0;i<count;i++) {
    run.detail='Anmeldung '+(i+1)+' / '+count;
    roster.push(await join('Lab'+id+'_'+(i+1)));
  }
  const groups=Array.from({length:count/size},(_,i)=>roster.slice(i*size,(i+1)*size));
  async function invite(a,b) {
    a.messages.length=b.messages.length=0;
    a.client.command('party invite '+b.name);
    await wait(()=>b.messages.some(s=>s.startsWith(a.name+' lädt dich')),'Party-Einladung');
    b.client.command('party accept '+a.name);
    await wait(()=>a.messages.includes(b.name+' ist der Party beigetreten.'),'Party-Beitritt');
  }
  if (party) for(const [a,b,c,d] of groups) {await invite(a,b); await invite(c,d);}
  const ratings=new Map();
  async function verifyRating(p,kit) {
    const key=p.name+kit;
    const expected=(ratings.get(key)??1000)+p.delta;
    p.messages.length=0;
    p.client.command('profile');
    await wait(()=>p.messages.some(s=>s.startsWith(kit+' | '+expected+' Elo |')),p.name+' Profil-Elo');
    ratings.set(key,expected);
  }
  async function play(group,kit,round) {
    await wait(()=>group.every(p=>p.status==='Kampf'), 'Countdown');
    verifyGroup(group,kit);
    if(scenario==='disconnect') {
      const [a,b]=group;
      const previous=b.original;
      lab.remove(b);
      await wait(()=>a.result==='win' && a.status==='Lobby','Disconnect-Sieg');
      group[1]=await join(b.name,b.ping,roster.indexOf(b));
      check(group[1].original===previous && a.delta===0,'Inventar oder Wertung nach Reconnect fehlerhaft.');
      await wait(()=>group.every(p=>inventory(p)===p.original && p.client.hp===20),'Inventar nach Reconnect');
      run.rounds++;run.wins++;run.losses++;
      lab.log(kit+' · Disconnect und Wiederbeitritt geprüft');
      return;
    } else if(scenario==='builduhc') {
      // Always use the same cell. A leftover block makes the next placement fail.
      const p=group.find(q=>q.client.pos[0]>0), c=p.client;
      check(c.slots[39]?.count===64,'BuildUHC-Material fehlt.');
      const pos=Buffer.alloc(8);
      pos.writeBigUInt64BE((10n<<38n)|(2n<<12n)|64n);
      c.send(54,Buffer.from([0,3]));
      c.send(66,vi(0),pos,vi(1),floats(.5,1,.5),Buffer.alloc(2),vi(round+1));
      await wait(()=>c.slots[39]?.count===63,'Blockplatzierung oder Arena-Reset');
      c.command('leave');
    } else {
      for(const p of group) {
        p.enemies=group.filter(q=>q!==p && (!party || p.team!==q.team)).map(q=>q.name);
        p.mode='fight';
      }
      const seconds=['gapple','boxing','soup','bridge','bedfight','fireballfight'].includes(kit)?90:30;
      const deadline=Date.now()+seconds*1000;
      while(!group.some(p=>p.result) && Date.now()<deadline) await sleep(100);
      if(!group.some(p=>p.result)) {
        run.forfeits++;
        lab.report(group[0].name+' · '+seconds+' s ohne Entscheidung, kontrollierte Aufgabe.',group);
        for(const p of group.slice(0,size/2)) if(p.status==='Kampf') p.client.command('leave');
      }
    }
    await wait(()=>group.every(p=>p.result && p.status==='Lobby'),'Ergebnis und Rückkehr');
    await wait(()=>group.every(p=>inventory(p)===p.original && p.client.hp===20),'Inventar und Leben nach dem Match');
    verifyScore(group,ranked);
    if(ranked) for(const p of group) await verifyRating(p,kit);
    run.wins+=size/2;
    run.losses+=size/2;
    run.rounds++;
    lab.log(kit+' · '+group.map(p=>p.name+(p.result==='win'?' ✓':'')).join(' / ')+' · geprüft');
  }
  for(let round=0;round<limit;round++) {
    const kit=scenario==='rotation'?kits[(kits.indexOf(run.kit)+round)%kits.length]:run.kit;
    run.detail='Runde '+(round+1)+' / '+limit+' · '+kit;
    // Confirm each pairing before entering the next pair into the same queue.
    const pending=[];
    for(const group of groups) {
      signal.throwIfAborted();
      for(const p of group) Object.assign(p,{mode:'passive',result:'',delta:null,enemies:null});
      const line=(party?'party 2v2 ':ranked?'ranked ':'queue ')+kit;
      group[0].client.command(line);
      group[size/2].client.command(line);
      await wait(()=>group.every(p=>['Countdown','Kampf'].includes(p.status)),'Paarung '+group[0].name,ranked?75000:12000);
      // Propagate the first failure immediately, even while the next pair is waiting.
      pending.push(play(group,kit,round).catch(error=>lab.controller.abort(error)));
    }
    await Promise.all(pending);
    signal.throwIfAborted();
  }
}
