export const kits = ['classic','nodebuff','combo','builduhc','boxing','sumo','soup','gapple',
  'bedfight','fireballfight','pearlfight','archer','bridge','stickfight'];
const profiles=[10,30,60,100,150];
export function resolvePing(value=0,index=0) {
  check(Number.isInteger(value) && (value===-1 || value===0 || (value>=10 && value<=150)),
    'Ping muss zwischen 10 und 150 ms liegen, 0 (aus) oder -1 (gemischt).');
  return value===-1 ? profiles[index%profiles.length] : value;
}
export const maxPlayers = 50;
export const skills = ['beginner','average','expert'];
export const styles = ['rush','strafe','reset','defensive'];
// Spread levels and styles so neighbours in a pairing differ.
export function lineup(skill,index) {
  if (!skill) return {};
  return {skill:skill==='mixed'?skills[index%3]:skill,style:styles[index%4]};
}
export const modes = ['fight','approach','passive'];
export const scenarios = ['rotation','ranked','disconnect','party','builduhc'];
export const validName = s => typeof s === 'string' && /^[a-zA-Z0-9_]{3,16}$/.test(s);
export function check(value, message) {
  if (!value) throw new Error(message);
}
export function config(input) {
  const {name, mode='fight', autoAccept=false, target='', skill, style} = input;
  check((skill===undefined || skills.includes(skill)) && (style===undefined || styles.includes(style)),'Unbekannte Spielstärke oder Strategie.');
  check(validName(name), 'Name muss aus 3–16 Buchstaben, Ziffern oder Unterstrichen bestehen.');
  check(modes.includes(mode) && typeof autoAccept === 'boolean', 'Ungültiges Verhalten.');
  check(target === '' || validName(target) && target.toLowerCase() !== name.toLowerCase(), 'Ungültiger Gegner.');
  resolvePing(input.ping);
  const {jitter=0,loss=0}=input;
  check(Number.isInteger(jitter)&&jitter>=0&&jitter<=100&&Number.isInteger(loss)&&loss>=0&&loss<=20,'Ungültiges Netzwerkprofil.');
  return {name, mode, autoAccept, target, ping:input.ping??0,...(input.jitter!==undefined?{jitter}:{}),...(input.loss!==undefined?{loss}:{}),
    ...(skill?{skill}:{}),...(style?{style}:{})};
}
export function plan({scenario, count, limit, kit, ping, skill}) {
  check(scenarios.includes(scenario) && kits.includes(kit), 'Unbekanntes Szenario oder Kit.');
  check(Number.isInteger(count) && count >= 2 && count <= maxPlayers && count % (scenario==='party'?4:2) === 0,
    '2–50 Spieler, gerade Anzahl, für 2v2 ein Vielfaches von vier.');
  check(Number.isInteger(limit) && limit >= 1 && limit <= 100, '1–100 Runden pro Gruppe.');
  resolvePing(ping);
  check(skill===undefined || skill==='mixed' || skills.includes(skill),'Unbekannte Spielstärke.');
  return {scenario,count,limit,kit:scenario==='builduhc'?'builduhc':kit,...(ping===undefined?{}:{ping}),...(skill?{skill}:{})};
}
export function command(raw) {
  check(typeof raw === 'string' && /^[A-Za-z0-9_ /-]{1,80}$/.test(raw),'Ungültiger Befehl.');
  const line=raw.trim().replace(/^\//,'').replace(/^obsidian +/i,'').replace(/ +/g,' ');
  const [cmd,arg,kit,...rest]=line.split(' ');
  check(!rest.length && (
    ['queue','ranked','unranked','top'].includes(cmd) && (!arg || kits.includes(arg)) && !kit ||
    cmd==='queue' && (
      arg==='status' && !kit || arg==='ping' && /^\d{1,4}$/.test(kit) && +kit<=1000 ||
      arg==='region' && kit && /^[a-zA-Z0-9-]{1,16}$/.test(kit)) ||
    cmd==='duel' && (['accept','deny'].includes(arg)?(!kit||validName(kit)):validName(arg)&&(!kit||kits.includes(kit))) ||
    ['accept','deny'].includes(cmd) && (!arg || validName(arg)) && !kit ||
    cmd==='spectate' && validName(arg) && !kit ||
    cmd==='party' && (
      arg==='invite' && validName(kit) || arg==='accept' && (!kit || validName(kit)) ||
      arg==='leave' && !kit || ['split','ffa','2v2'].includes(arg) && (!kit || kits.includes(kit))
    ) ||
    cmd==='vote' && /^(citadel|oasis|glacier|highlands|zenith|ember|dohyo|sakura|reef|eclipse)$/i.test(arg) && !kit ||
    ['leave','rematch','profile','history','kits','practice'].includes(cmd) && !arg
  ),'Nur Practice-Befehle sind verfügbar.');
  return line;
}

// Interpret only complete system messages, never text typed by a chat participant.
export function update(p,e) {
  if (e.type==='close') { p.status='Getrennt'; return; }
  if (e.type==='teleport' && e.pos[1]===92) {
    Object.assign(p,{status:'Lobby',kit:'',opponent:'',team:0});
    return;
  }
  if (e.type!=='chat') return;
  const s=e.text;
  let m;
  if ((m=/^Warteschlange: (\w+)/.exec(s))) {
    p.status='Warteschlange'; p.kit=m[1];
  } else if ((m=/^(\w+) (?:gegen (\w+)|Team (\d+)|FFA) auf (\w+)\. Start in 3\.\.\.$/.exec(s))) {
    Object.assign(p,{kit:m[1],opponent:m[2]||'',team:Number(m[3]||0),map:m[4],status:'Countdown',result:'',delta:null});
  } else if (s==='Los!' && p.status==='Countdown') p.status='Kampf';
  else if (/^(Ausgeschieden\.|Zuschauer \|)/.test(s)) p.status='Zuschauer';
  else if (/^(Warteschlange verlassen|Team-Warteschlange verlassen)\./.test(s)) {
    p.status='Lobby'; p.kit='';
  } else if ((m=/^Du hast (gewonnen!|verloren\.)$/.exec(s))) {
    p.result=m[1]==='gewonnen!'?'win':'loss';
    if(p.status==='Kampf') p.status='Rundenende';
  } else if ((m=/^\d+ Treffer \| [\d.]+ Schaden \| ([+-]\d+) Elo$/.exec(s))) p.delta=Number(m[1]);
  else if (s==='Zeitlimit erreicht. Unentschieden.') p.result='draw';
  else if (e.system!==false && p.autoAccept && p.status==='Lobby') {
    if ((m=/^(\w+) fordert dich heraus \(/.exec(s)) && validName(m[1])) return 'accept '+m[1];
    if ((m=/^(\w+) lädt dich in die Party ein\./.exec(s)) && validName(m[1])) return 'party accept '+m[1];
  }
}
