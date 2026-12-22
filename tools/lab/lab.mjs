import {setTimeout as delay} from 'node:timers/promises';
import {snapshot,observeAction,blockChange} from './monitor.mjs';
import {connect} from './client.mjs';
import {createFighter} from './fight.mjs';
import {check,config,plan,command,update,resolvePing,kits,maxPlayers} from './rules.mjs';
import {automate} from './scenarios.mjs';

export class Lab {
  players=new Map();
  events=[];
  reports=[];
  report(reason,group=[...this.players.values()]) {
    const {players,guests}=snapshot(group);
    this.reports.unshift(structuredClone({time:new Date().toISOString(),reason,
      scenario:this.run?.running?this.run.scenario:'manual',players,guests,
      metrics:this.server.metrics,events:this.events.slice(-20)}));
    this.reports.length=Math.min(10,this.reports.length);
    this.log('Diagnose · '+reason);
  }
  run=null;
  lifetime=new AbortController();
  constructor(server) { this.server=server; }
  log(text) {
    this.events.push({time:new Date().toISOString(),text:String(text).slice(0,320)});
    if(this.events.length>180) this.events.shift();
  }
  state() {
    const {players,guests}=snapshot(this.players.values());
    return {autoKits:kits,port:this.server.port,serverReady:this.server.ready,metrics:this.server.metrics,
      players,guests,connected:players.filter(p=>p.status!=='Verbindet').length,events:this.events,run:this.run,reports:this.reports};
  }
  receive(p,e) {
    if(this.players.get(p.key)!==p) return;
    if(e.type==='close') {
      this.players.delete(p.key);
      this.log(p.name+' · '+e.reason);
      if(this.run?.running && !this.controller.signal.aborted) this.controller.abort(Error(p.name+' unerwartet getrennt.'));
      return;
    }
    const before=p.status;
    const reply=update(p,e);
    if(before!==p.status && p.status==='Countdown') Object.assign(p,{started:Date.now(),arena:null,attacks:0,slot:0,until:0,yaw:null,actionAt:null,edits:null});
    if(before!==p.status && ['Countdown','Lobby','Zuschauer'].includes(p.status)) p.fighter?.reset();
    if(e.type==='teleport') Object.assign(p,{velocity:null,motionAt:null,impulse:null,impulseAt:null,
      attackAt:null,attackTarget:null,reach:null,pitch:0,sneak:false});
    if(e.type==='velocity') Object.assign(p,{impulse:e.velocity,impulseAt:Date.now()});
    blockChange(p,e);
    p.fighter?.event(e);
    if(e.type==='chat') {
      p.messages.push(e.text);
      if(p.messages.length>48) p.messages.shift();
      if(!this.run?.running || /gewonnen|verloren|Fehler/.test(e.text)) this.log(p.name+' · '+e.text);
      if(reply && p.client) p.client.command(command(reply));
    }
  }
  async add(input,signal=this.lifetime.signal) {
    const opts=config(input), key=opts.name.toLowerCase();
    check(this.server.ready,'Testserver noch nicht bereit.');
    check(!this.players.has(key) && this.players.size<maxPlayers,'Name belegt oder 50 Testspieler erreicht.');
    const p={...opts,ping:resolvePing(opts.ping,this.players.size),key,messages:[],kit:'',status:'Verbindet',cancel:new AbortController()};
    this.players.set(key,p);
    try {
      p.client=await connect({name:p.name,port:this.server.port,ping:p.ping,jitter:p.jitter,loss:p.loss,
        signal:AbortSignal.any([signal,p.cancel.signal]),onEvent:e=>this.receive(p,e)});
      check(!p.client.closed && this.players.get(key)===p,'Anmeldung abgebrochen.');
      const send=p.client.send.bind(p.client);
      p.client.send=(kind,...fields)=>{
        observeAction(p,kind,fields);
        return send(kind,...fields);
      };
      p.fighter=createFighter(p.client,{skill:p.skill,style:p.style,random:this.random});
      if(p.status==='Verbindet') p.status='Lobby';
      this.log(p.name+' · verbunden');
      return p;
    } catch(error) {
      this.remove(p);
      throw error;
    }
  }
  remove(p) {
    if(this.players.get(p.key)!==p) return;
    this.players.delete(p.key);
    p.cancel.abort();
    p.client?.close();
    this.log(p.name+' · entfernt');
  }
  clear() { for(const p of this.players.values()) this.remove(p); }
  tick() {
    for(const p of this.players.values()) {
      if(p.status!=='Kampf' || !p.fighter) continue;
      try {p.fighter.tick(p.mode,p.enemies||p.target||p.opponent,p.kit);}
      catch(error) {
        this.log(p.name+' · '+error.message);
        if(this.run?.running) this.controller.abort(error);
        else this.remove(p);
      }
    }
  }
  async action(input) {
    check(input && typeof input==='object','Ungültige Eingabe.');
    if(input.action==='stop') {
      check(this.run?.running,'Kein laufender Durchgang.');
      if(input.started!=null) check(this.run.started===input.started,'Diese Testserie ist bereits beendet.');
      this.controller.abort();
      return;
    }
    check(!this.run?.running,'Bitte zuerst die Automatisierung stoppen.');
    check(this.server.ready,'Testserver ist nicht bereit.');
    if(input.action==='start') {
      const options=plan(input);
      check(!this.players.size,'Bitte zuerst alle manuellen Testspieler entfernen.');
      const run=this.run={...options,running:true,started:new Date().toISOString(),rounds:0,
        wins:0,losses:0,errors:0,forfeits:0,detail:'Prüfe Serverbelegung'};
      this.controller=new AbortController();
      this.task=this.execute(run,this.controller);
      return;
    }
    if(input.action==='clear') return this.clear();
    if(input.action==='add') {await this.add(input);return;}
    const p=this.players.get(String(input.name).toLowerCase());
    check(p,'Unbekannter Testspieler.');
    if(input.action==='remove') return this.remove(p);
    if(input.action==='configure') {
      Object.assign(p,config({...p,...input,name:p.name}));
      p.ping=resolvePing(p.ping,[...this.players.values()].indexOf(p));
      if(p.client) Object.assign(p.client,{ping:p.ping,jitter:p.jitter,loss:p.loss});
      this.log(p.name+' · Verhalten aktualisiert');
      return;
    }
    check(input.action==='command' && p.client && !p.client.closed,'Keine aktive Verbindung.');
    const line=command(input.line);
    p.client.command(line);
    this.log(p.name+' → /obsidian '+line);
  }
  async execute(run,controller) {
    const {signal}=controller;
    // Record evidence before the same abort tears down all participant sockets.
    const captureFailure=()=>{
      if(signal.reason?.name!=='AbortError') this.report('Fehler · '+signal.reason.message);
    };
    signal.addEventListener('abort',captureFailure,{once:true});
    this.log('Start · '+run.scenario+' · '+run.count+' Testspieler');
    try {
      // A completed run closes the sockets before the next game tick
      // removes their players. Never join until the server confirms zero.
      let occupied=await this.server.population();
      for(let attempt=0;occupied>0 && attempt<4;attempt++){
        await delay(125,undefined,{signal});
        occupied=await this.server.population();
      }
      check(occupied===0,'Für automatische Tests bitte Minecraft vom Testserver trennen.');
      signal.throwIfAborted();
      await automate(this,run,signal);
      run.detail='Abgeschlossen · '+run.rounds+' Matches · '+run.forfeits+' Aufgaben nach Zeitlimit';
    } catch(error) {
      const reason=signal.aborted?signal.reason:error;
      if(reason?.name==='AbortError') run.detail='Gestoppt';
      else { run.errors++; run.detail='Fehler · '+reason.message; if(!signal.aborted) this.report(run.detail); }
    } finally {
      signal.removeEventListener('abort',captureFailure);
      this.clear();
      controller.abort();
      run.running=false;
      this.log(run.detail);
    }
  }
  async shutdown() {
    this.controller?.abort();
    this.clear();
    this.lifetime.abort();
    await this.task;
  }
}
