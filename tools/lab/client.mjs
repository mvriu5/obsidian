// A single loopback-only Obsidian Practice session. Importing opens no sockets.
import { createHash } from 'node:crypto';
import { Socket } from 'node:net';
import { Frames, Reader, vi, str, messageText } from './codec.mjs';
export { vi, floats } from './codec.mjs';

const host='127.0.0.1';
// Delay each direction by half a simulated round trip. A FIFO preserves TCP
// ordering when the user reduces the latency while packets are in flight.
export class Link {
  queue=[];
  bytes=0;
  timer=null;
  constructor(deliver,fail) { this.deliver=deliver; this.fail=fail; }
  push(data,ms) {
    if(!ms && !this.queue.length) return this.deliver(data);
    this.bytes+=data.length;
    if(this.bytes>8*1024*1024 || this.queue.length>=4096) return this.fail('Latency backlog exceeded');
    this.queue.push({data,at:performance.now()+ms});
    if(!this.timer) this.drain();
  }
  drain() {
    this.timer=null;
    while(this.queue.length) {
      const {at,data}=this.queue[0];
      const remaining=at-performance.now();
      if(remaining>0) {
        this.timer=setTimeout(()=>this.drain(),Math.ceil(remaining));
        return;
      }
      this.queue.shift();
      this.bytes-=data.length;
      this.deliver(data);
    }
  }
  clear() {
    clearTimeout(this.timer);
    this.timer=null;
    this.bytes=0;
    this.queue.length=0;
  }
}
// Model a retransmission stall, never discard bytes from the framed TCP stream.
export function networkDelay(client,random=Math.random) {
 const base=client.ping/2,jitter=client.jitter||0,loss=client.loss||0;
 const noise=jitter?(random()*2-1)*jitter:0;
 const stall=loss&&random()*100<loss?Math.max(client.ping,100):0;
 return Math.max(0,base+noise)+stall;
}
const vanilla=Buffer.concat([vi(1),str('minecraft'),str('core'),str('26.4.1')]);

export function identity(name) {
  const uuid=createHash('sha256').update('obsidian-lab:'+name.toLowerCase()).digest().subarray(0,16);
  uuid[6]=(uuid[6]&15)|128;
  uuid[8]=(uuid[8]&63)|128;
  return uuid;
}

// Kept independent of TCP so packet fixtures can be checked without a server.
export class Session {
  peers=new Map();
  profiles=new Map();
  slots=Array.from({length:46},()=>({item:0,count:0}));
  state=0;
  hp=20;
  pos=[0,0,0];
  closed=false;
  constructor(name,write,emit,close) {
    this.name=name;
    this.write=write;
    this.emit=emit;
    this.close=close;
  }
  send(id,...fields) {
    if(this.closed) return false;
    if(id===30 || id===31) this.pos=new Reader(Buffer.concat(fields)).xyz();
    this.write(id,...fields);
    return !this.closed;
  }
  command(line) {
    const cmd=line.trim().replace(/^\//,'');
    if (!cmd || cmd.startsWith('/') || /[\r\n\0]/.test(line) || Buffer.byteLength(cmd)>1015) throw Error('Invalid command');
    return this.send(7,str(/^(?:obsidian|duel|accept|deny)(?: |$)/i.test(cmd)?cmd:'obsidian '+cmd));
  }
  receive(id,data) {
    const r=new Reader(data);
    switch(id) {
      case 51: this.id=data.readInt32BE(); break;
      case 46: this.send(28,data); break;
      case 33: throw Error(r.component());
      case 90: case 115: case 117: case 125:
        this.emit({type:'chat',text:messageText(id,data),system:id===125&&data.at(-1)===0});
        break;
      case 74: {
        const ticket=r.int(), start=r.i;
        if(data.length!==start+60 || data.readInt32BE(start+56)) throw Error('Unsupported teleport');
        this.pos=r.xyz();
        this.send(0,vi(ticket),data.subarray(start,start+24),data.subarray(start+48,start+56));
        this.emit({type:'teleport',pos:[...this.pos]});
        break;
      }
      case 107: this.hp=data.readFloatBE(); break;
      case 104:
        if(r.int()===this.id) this.emit({type:'velocity',velocity:r.velocity()});
        break;
      case 9: this.emit({type:'block',pos:r.blockPos(),state:r.int()}); break;
      case 19: {
        if(r.int()!==0) break;
        this.state=r.int();
        if(r.int()!==46) throw Error('Unexpected player inventory');
        this.slots=Array.from({length:46},()=>r.stack());
        break;
      }
      case 21: {
        if(r.int()!==0) break;
        this.state=r.int();
        const slot=r.bytes(2).readInt16BE();
        if(slot>=0 && slot<46) this.slots[slot]=r.stack();
        break;
      }
      case 72: {
        // Obsidian sends one profile per add. Tab updates use a different mask.
        if(r.int()!==13 || r.int()!==1 || data.at(-1)!==1) break;
        const uuid=r.bytes(16).toString('hex');
        this.profiles.set(uuid,r.bytes(r.int()).toString());
        break;
      }
      case 71:
        for(let n=r.int();n>0;n--) this.profiles.delete(r.bytes(16).toString('hex'));
        break;
      case 1: {
        const entity=r.int(), name=this.profiles.get(r.bytes(16).toString('hex'));
        if(r.int()!==161 || !name || this.id===entity) break;
        const [x,y,z]=r.xyz();
        this.peers.set(entity,{id:entity,name,x,y,z});
        break;
      }
      case 102: {
        const peer=this.peers.get(r.int());
        if(peer && data[r.i]===0 && data[r.i+1]===0) peer.sneak=!!(data[r.i+2]&2);
        break;
      }
      case 36: case 56: case 58: {
        const peer=this.peers.get(r.int());
        if (!peer || r.int()>1) break;
        const old=[peer.x,peer.y,peer.z];
        if(id===36) {
          [peer.x,peer.y,peer.z]=r.xyz();
          peer.yaw=r.bytes(4).readFloatBE();
          peer.pitch=r.bytes(4).readFloatBE();
        } else if(id===56) for(const axis of ['x','y','z']) {
          const delta=r.bytes(2).readInt16BE();
          if(delta) peer[axis]=(Math.round(peer[axis]*4096)+delta)/4096;
        }
        if(id!==36) {
          peer.yaw=r.bytes(1).readInt8()*360/256;
          peer.pitch=r.bytes(1).readInt8()*360/256;
        }
        const now=Date.now();
        const ticks=Math.max(1,(now-(peer.motionAt??now))/50);
        peer.velocity=[peer.x,peer.y,peer.z].map((n,i)=>id===36?0:(n-old[i])/ticks);
        peer.motionAt=now;
        break;
      }
      case 86: {
        const peer=this.peers.get(r.int());
        if(peer) peer.yaw=r.bytes(1)[0]*360/256;
        break;
      }
      case 124: {
        const peer=this.peers.get(r.int());
        if(peer) peer.actionAt=Date.now();
        break;
      }
      case 79:
        for(let n=r.int();n>0;n--) this.peers.delete(r.int());
        break;
    }
  }
}

export async function connect({name,port=25566,signal,onEvent=()=>{},ping=0,jitter=0,loss=0}) {
  if(typeof name!=='string' || !/^[a-zA-Z0-9_]{3,16}$/.test(name)) throw Error('Invalid player name');
  if(port!==25566) throw Error('Invalid local port');
  signal?.throwIfAborted();
  const socket=new Socket();
  const frames=new Frames();
  const chunks=new Set();
  let phase='login',threshold,packs=false,teleported=false,ready=false;
  return new Promise((resolve,reject)=>{
    const client=new Session(name,write,onEvent,()=>finish('Disconnected'));
    Object.assign(client,{ping,jitter,loss});
    const incoming=new Link(chunk=>{
      try { frames.feed(chunk,receive); }
      catch(e) { finish(e.message); }
    },finish);
    const outgoing=new Link(packet=>{
      if(socket.writableLength>1048576) return finish('Write backlog exceeded');
      socket.write(packet);
    },finish);
    const timer=setTimeout(()=>finish('Login timeout'),30000);
    function abort() { finish('Cancelled'); }
    function finish(reason) {
      if(client.closed) return;
      client.closed=true;
      incoming.clear();
      outgoing.clear();
      clearTimeout(timer);
      signal?.removeEventListener('abort',abort);
      socket.destroy();
      if(!ready) reject(Error(reason));
      try { onEvent({type:'close',reason}); } catch { /* Already closed. */ }
    }
    function write(id,...fields) {
      outgoing.push(frames.encode(id,...fields),ready?networkDelay(client):0);
    }
    function receive(id,data) {
      if(client.closed) return;
      if(phase==='login') {
        if(id===3) {
          threshold=new Reader(data).int();
          if(threshold<0) throw Error('Invalid compression threshold');
          return;
        }
        if(id===1) throw Error('Online mode is not supported. Use an isolated local server.');
        if(id!==2 || data.at(-1)!==(threshold===undefined?0:2)) throw Error('Offline login refused');
        write(3);
        frames.threshold=threshold;
        phase='configuration';
        return;
      }
      if(phase==='configuration') {
        if(id===15) {
          if(!data.equals(vanilla)) throw Error('Expected Obsidian Java 26.4.1');
          packs=true;
          write(7,vanilla);
        } else if(id===3 && packs) {
          write(3);
          phase='play';
        } else if(id===2) throw Error('Configuration refused');
        else if(id===4) write(4,data);
        return;
      }
      client.receive(id,data);
      if(ready || client.closed) return;
      if(id===74) teleported=true;
      if(id===47) chunks.add(data.subarray(0,8).toString('hex'));
      // The minimum supported view radius is two. Further columns stream normally.
      if(teleported && client.id!==undefined && chunks.size>=25) {
        clearTimeout(timer);
        write(44);
        ready=true;
        resolve(client);
      }
    }
    signal?.addEventListener('abort',abort,{once:true});
    socket.on('error',e=>finish(e.message));
    socket.on('close',()=>finish('Connection closed during '+phase));
    socket.on('data',chunk=>incoming.push(chunk,ready?networkDelay(client):0));
    socket.setTimeout(45000,()=>finish('Server timeout'));
    socket.setNoDelay();
    socket.connect({port,host},()=>{
      if(client.closed) return;
      const encoded=Buffer.alloc(2);
      encoded.writeUInt16BE(port);
      write(0,vi(779),str(host),encoded,vi(2));
      write(0,str(name),identity(name));
    });
  });
}
