// Start the supplied loopback profile and check that authentication is required.
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {resolve} from 'node:path';
import {createConnection} from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';
import assert from 'node:assert/strict';
const env={...process.env};
delete env.OBSIDIAN_VELOCITY_SECRET;
const c=spawn(resolve(process.argv[2]??'obsidian-0.8.1.exe'),[],{cwd:resolve('online-test'),env,windowsHide:true});
const closed=once(c,'close');
let log='',s;
c.stdout.on('data',data=>log+=data);
c.stderr.on('data',data=>log+=data);
try{
 for(let i=0;i<200&&!log.includes('help for commands')&&c.exitCode===null;i++)await delay(50);
 assert(log.includes('127.0.0.1:25566 | online |'),log);
 s=createConnection({host:'127.0.0.1',port:25566});
 s.setTimeout(5000,()=>s.destroy(Error('timeout')));
 await once(s,'connect');
 const packet=(...bytes)=>Buffer.from([bytes.length,...bytes]);
 const text=str=>[str.length,...Buffer.from(str)];
 s.write(Buffer.concat([packet(0,0x8b,6,...text('127.0.0.1'),0x63,0xde,2),
   packet(0,...text('TestLogin'),...Buffer.alloc(16,7))]));
 let buf=Buffer.alloc(0);
 for await(const data of s){
   buf=Buffer.concat([buf,data]);
   if(buf.length<3)continue;
   const width=buf[0]<128?1:2;
   const len=width===1?buf[0]:(buf[0]&127)+128*buf[1];
   if(buf.length<width+len)continue;
   assert.equal(buf[width],1,'expected online key exchange');
   assert(len>=44);
   console.log('PASS online server requests Java authentication on loopback');
   break;
 }
 assert(buf.length>=44,'missing online challenge');
}finally{
 s?.destroy();
 if(c.exitCode===null)c.stdin.write('obsidian stop\n');
 const timer=setTimeout(()=>c.kill(),5000);
 await closed.finally(()=>clearTimeout(timer));
}
