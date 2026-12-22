import { spawn } from 'node:child_process';
import { access, mkdtemp, writeFile } from 'node:fs/promises';
import { createInterface } from 'node:readline';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import {check} from './rules.mjs';

export const labDashboardPort=8767;
export const labDashboardUrl="http://127.0.0.1:"+labDashboardPort;
export const settings = (port,dashboard=false) => [
  'port='+port,'view_distance=4','local_admin=false','operators=[]','pvp=true',
  '[practice]','enabled=true','lobby=true',
  '[network]','dashboard_port='+(dashboard?labDashboardPort:0),'bind="127.0.0.1"','online_mode=false','max_players=60','compression=256',
  'motd="Obsidian Practice Lab"','[combat]',''
].join('\n');

export class Sandbox {
  port=25566;
  ready=false;
  constructor(exe) { this.exe=exe; }
  metrics={players:null,tps:null,mspt:null,memoryMiB:null};
  async start(log,exit,dashboard=false) {
    const managed=process.argv.includes('--managed') && process.env.OBSIDIAN_LAB_EXE;
    const exe=this.exe||managed||fileURLToPath(new URL('../../obsidian-0.30.exe',import.meta.url));
    await access(exe).catch(()=>{throw Error('Server-Build für das Lab fehlt im Projektordner.');});
    this.dir=await mkdtemp(join(tmpdir(),'obsidian-lab-'));
    await writeFile(join(this.dir,'obsidian.toml'),settings(this.port,dashboard),{flag:'wx'});
    if(this.stopping) throw Error('Start abgebrochen.');
    const env={...process.env};
    for(const k of Object.keys(env)) if(k.toUpperCase().startsWith('OBSIDIAN_')) delete env[k];
    if(dashboard) env.OBSIDIAN_STANDALONE_LAB='1';
    else env.OBSIDIAN_NO_DASHBOARD='1';
    const child=this.child=spawn(exe,[],{cwd:this.dir,env,windowsHide:true});
    child.stdin.on('error',()=>{});
    this.done=new Promise(resolve=>{
      child.once('close',code=>{
        this.ready=false;
        this.finishPoll?.(null);
        this.monitor?.kill();
        clearInterval(this.interval);
        resolve();
        if(!this.stopping) exit('Testserver beendet ('+code+'). Ist Port 25566 belegt?');
      });
    });
    child.stderr.on('data',data=>{log(data.toString().trim());console.error(data.toString().trim());});
    await new Promise((resolve,reject)=>{
      let gameReady=false,uiReady=!dashboard;
      const timer=setTimeout(()=>reject(Error(uiReady?'Startzeit überschritten.':'Lab-Dashboard nicht bereit. Port 8767 und Serverversion prüfen.')),30000);
      child.once('error',reject);
      child.once('close',()=>{clearTimeout(timer);reject(Error('Testserver konnte nicht starten.'));});
      createInterface({input:child.stdout}).on('line',line=>{
        if(line.trim()==="Dashboard  "+labDashboardUrl) uiReady=true;
        if(line.includes('127.0.0.1:'+this.port+' | offline') && line.includes('help for commands')) {
          gameReady=true;
        }
        if(!this.ready && gameReady && uiReady) {
          clearTimeout(timer);
          this.ready=true;
          resolve();
        }
        const stats=/^players=(\d+) packets=\d+ tps=([\d.]+) mspt=([\d.]+)$/.exec(line);
        if(stats) {
          Object.assign(this.metrics,{players:+stats[1],tps:+stats[2],mspt:+stats[3]});
          this.finishPoll?.(+stats[1]);
        }
      });
    });
    if(process.platform==='win32') {
      const code='$p=Get-Process -Id '+child.pid+';while($null -ne [Console]::ReadLine()){$p.Refresh();[Console]::WriteLine($p.WorkingSet64)}';
      this.monitor=spawn('powershell.exe',['-NoProfile','-NonInteractive','-Command',code],{windowsHide:true});
      this.monitor.stdin.on('error',()=>{});
      this.monitor.on('error',()=>{this.monitor=null;});
      this.monitor.stderr.resume();
      createInterface({input:this.monitor.stdout}).on('line',line=>{
        if(/^\d+$/.test(line)) this.metrics.memoryMiB=Math.round(Number(line)/1048576);
      });
    }
    this.interval=setInterval(()=>{
      if(!this.ready) return;
      if(!this.finishPoll) child.stdin.write('obsidian stats\n');
      this.monitor?.stdin.write('sample\n');
    },5000);
    log('Lokaler Testserver bereit · 127.0.0.1:'+this.port);
  }
  async population() {
    check(this.ready,'Testserver ist aus.');
    return new Promise((resolve,reject)=>{
      const timeout=setTimeout(()=>this.finishPoll?.(null),5000);
      this.finishPoll=n=>{
        clearTimeout(timeout);
        this.finishPoll=null;
        if(n===null) reject(Error('Keine Antwort vom Testserver.'));
        else resolve(n);
      };
      this.child.stdin.write('obsidian stats\n');
    });
  }
  async stop() {
    this.stopping=true;
    clearInterval(this.interval);
    this.monitor?.kill();
    const child=this.child;
    if(!child || child.exitCode!==null || child.signalCode!==null) return;
    child.stdin.end('obsidian stop\n');
    const timer=setTimeout(()=>child.kill(),12000);
    await this.done;
    clearTimeout(timer);
  }
}
