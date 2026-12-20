// Wire subset emitted by Obsidian Java protocol 779. No I/O.
import { deflateSync, inflateSync } from 'node:zlib';

export function vi(value) {
  const b = [];
  do {
    const n = value & 127;
    value >>>= 7;
    b.push(value ? n | 128 : n);
  } while (value);
  return Buffer.from(b);
}

export function floats(...values) {
  const b = Buffer.alloc(values.length * 4);
  values.forEach((value,i) => b.writeFloatBE(value, i*4));
  return b;
}

const sized = b => Buffer.concat([vi(b.length),b]);
export const str = text => sized(Buffer.from(text));

function parse(data, start) {
  let n = 0;
  for (let i=0; i<5; i++) {
    if (start + i >= data.length) return;
    const byte = data[start+i];
    if (i===4 && byte > 15) throw Error('Invalid VarInt');
    n |= (byte & 127) << (7*i);
    if (byte < 128) return [n,i+1];
  }
}

export class Reader {
  constructor(data) { this.data=data; this.i=0; }
  bytes(n) {
    if (n<0 || this.i+n>this.data.length) throw Error('Truncated field');
    const start=this.i;
    this.i+=n;
    return this.data.subarray(start,this.i);
  }
  int() {
    const parsed=parse(this.data,this.i);
    if (!parsed) throw Error('Truncated VarInt');
    this.i+=parsed[1];
    return parsed[0];
  }
  xyz() { return [0,1,2].map(()=>this.bytes(8).readDoubleBE()); }
  utf() {
    const b=this.bytes(this.bytes(2).readUInt16BE());
    // Java modified UTF-8 represents supplementary characters as two UTF-16 units.
    let s='';
    for (let i=0;i<b.length;) {
      const first=b[i++];
      if (first < 128) s+=String.fromCharCode(first);
      else {
        const extra=first<224 ? 1 : 2;
        let code=first & (extra===1 ? 31 : 15);
        for (let j=0;j<extra;j++) {
          const next=b[i++];
          if ((next&192)!==128) throw Error('Invalid modified UTF-8');
          code=(code<<6)|(next&63);
        }
        s+=String.fromCharCode(code);
      }
    }
    return s;
  }
  component() {
    // Anonymous network NBT. Read only visible text, even when click/hover
    // metadata contains its own nested components or command strings.
    let remaining=4096;
    const read=(type,depth,visible)=>{
      if(depth>32 || --remaining<0) throw Error('NBT component too complex');
      if(type===8) {
        const value=this.utf();
        return visible?value:'';
      }
      let text='',extra='';
      if(type===10) {
        for(let child;(child=this.bytes(1)[0])!==0;) {
          const key=this.utf();
          const value=read(child,depth+1,visible&&(key==='text'||key==='extra'));
          if(key==='text') text=value;
          if(key==='extra') extra=value;
        }
        return text+extra;
      }
      if(type===9) {
        const child=this.bytes(1)[0],length=this.bytes(4).readInt32BE();
        if(length<0 || length>remaining) throw Error('Invalid NBT list length');
        for(let i=0;i<length;i++) text+=read(child,depth+1,visible);
        return text;
      }
      if(type>=1&&type<=6) this.bytes([0,1,2,4,8,4,8][type]);
      else if(type===7||type===11||type===12) this.bytes(this.bytes(4).readInt32BE()*(type===7?1:type===11?4:8));
      else throw Error('Unsupported NBT tag '+type);
      return '';
    };
    const tag=this.bytes(1)[0];
    if(![8,9,10].includes(tag)) throw Error('Expected NBT text component');
    return read(tag,0,true);
  }
  stack() {
    const count=this.int();
    if (!count) return {count,item:0};
    const s={count,item:this.int(),enchants:{}};
    const components=this.int(),removed=this.int();
    for(let i=0;i<components;i++){
      const type=this.int();
      switch(type) {
        case 3: s.damage=this.int(); break;
        case 6: s.name=this.component(); break;
        case 13:
          for(let n=this.int();n>0;n--) s.enchants[this.int()]=this.int();
          break;
        case 37: this.bytes(37); s.blocking=true; break;
        case 54:
          if(this.int()!==1) throw Error('Unsupported potion');
          s.potion=this.int(); this.bytes(3); break;
        case 56:
          for(let n=this.int();n>0;n--) s.stew=[this.int(),this.int()];
          break;
        default: throw Error('Unsupported component '+type);
      }
    }
    for(let i=0;i<removed;i++) this.int();
    return s;
  }
  velocity() {
    if (this.data.length-this.i===1 && this.int()===0) return [0,0,0];
    const v=this.bytes(6);
    const bits=BigInt(v.readUInt16LE()) | (BigInt(v.readUInt32BE(2)) << 16n);
    const scale=(v[0]&3)+((v[0]&4) ? this.int()*4 : 0);
    return [3n,18n,33n].map(n=>(Number((bits>>n)&32767n)/16383-1)*scale);
  }
  blockPos() {
    const p=this.bytes(8).readBigUInt64BE();
    const axis=(bits,shift)=>Number(BigInt.asIntN(bits,p>>shift));
    return [axis(26,38n),axis(12,0n),axis(26,12n)];
  }
}

export function messageText(id,data) {
  const reader=new Reader(data);
  const raw=reader.component();
  const notice='§d§l◆ §8┃ ';
  if(id===125) {
    if(reader.i+1!==data.length||data[reader.i]>1) throw Error('Invalid overlay flag');
    // Never strip a player chat prefix when matching server invitations.
    if(!raw.startsWith(notice)) return raw;
  }
  return (id===125?raw.slice(notice.length):raw)
    .replace(/§[0-9a-fklmnor]/gi,'').replaceAll(' ┃ ',' | ').replaceAll(' • ',' · ');
}

// A frame handler may change the compression threshold between two packets
// delivered by the same TCP read (login success and configuration).
export class Frames {
  pending=Buffer.alloc(0);
  threshold=undefined;
  encode(id,...fields) {
    const raw=Buffer.concat([vi(id),...fields]);
    if(this.threshold===undefined) return sized(raw);
    return sized(raw.length<this.threshold ? Buffer.concat([vi(0),raw]) :
      Buffer.concat([vi(raw.length),deflateSync(raw)]));
  }
  feed(chunk,receive) {
    const data=this.pending.length ? Buffer.concat([this.pending,chunk]) : chunk;
    let offset=0;
    while(offset<data.length) {
      const header=parse(data,offset);
      if(!header) break;
      const [length,width]=header;
      if(length<1 || length>2097151) throw Error('Invalid packet length');
      const end=offset+width+length;
      if(end>data.length) break;
      let body=data.subarray(offset+width,end);
      offset=end;
      if(this.threshold!==undefined) {
        const r=new Reader(body);
        const size=r.int();
        body=body.subarray(r.i);
        if(size) {
          if(size<this.threshold || size>2097151) throw Error('Invalid compressed length');
          body=inflateSync(body,{maxOutputLength:size});
          if(body.length!==size) throw Error('Truncated packet');
        } else if(body.length>=this.threshold) throw Error('Missing compression');
      }
      const r=new Reader(body);
      receive(r.int(),body.subarray(r.i));
    }
    this.pending=offset===data.length ? Buffer.alloc(0) : data.subarray(offset);
  }
}
