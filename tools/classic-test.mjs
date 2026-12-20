// Run by check.mjs against a fresh server with two independent Java sessions.
import {strict as assert} from 'node:assert';
import {setTimeout as delay} from 'node:timers/promises';
import {join,clients,until} from './core.mjs';
import {observe,vi,floats} from './items-test.mjs';

try {
  const a=await join('CoreAlpha',false,observe);
  const b=await join('CoreBravo',false,observe);
  for(const name of ['CoreAlpha','CoreBravo'])process.send('give '+name+' diamond_sword');
  process.send('give CoreBravo milk_bucket');
  await until(()=>a.slots[36]?.item===1073&&b.slots[37]?.item===1158,'starter test equipment');
  const flags=bits=>a.packet(43,vi(bits));
  const near=(actual,expected)=>assert(Math.abs(actual-expected)<0.0001,actual+' vs '+expected);
  // Block while facing the attacker. A use acknowledgement is the barrier.
  b.socket.write(b.packet(67,vi(0),vi(1),floats(180,0)));
  await until(()=>b.acks.has(1),'sword use');
  a.socket.write(Buffer.concat([flags(65),a.hit(b)]));
  await until(()=>b.velocity&&b.hp.at(-1)===15.5,'blocked sprint attack');
  near(b.velocity[2],0.9);
  // Dropping forward and resuming it re-arms sprint. Switching slots breaks guard.
  b.socket.write(Buffer.concat([b.packet(54,Buffer.from([0,1])),b.packet(67,vi(0),vi(2),floats(180,0))]));
  await until(()=>b.acks.has(2)&&b.slots[37]?.item===1151,'milk leaves one bucket');
  a.socket.write(Buffer.concat([flags(64),flags(65),a.hit(b)]));
  await until(()=>b.hp.at(-1)===7.5&&b.impulses===2,'W tap and unblocked damage');
  near(b.velocity[2],0.9);
  await delay(600);
  // Backwards input must not keep the sprint bonus.
  a.socket.write(Buffer.concat([a.packet(54,Buffer.from([0,1])),flags(64),flags(65),flags(66),a.hit(b)]));
  await until(()=>b.hp.at(-1)===6.5&&b.impulses===3,'backwards tap');
  near(b.velocity[2],0.4);
  await delay(600);
  // Two players attacking in the same interval should both be able to deal damage.
  a.socket.write(Buffer.concat([flags(65),a.hit(b)]));
  b.socket.write(Buffer.concat([b.packet(54,Buffer.from([0,0])),b.hit(a)]));
  await until(()=>b.hp.at(-1)===5.5&&a.hp.at(-1)===12&&b.impulses===4,'reciprocal attacks');
  near(b.velocity[2],0.9);
  console.log('PASS sword guard, milk, slot change, W/S tapping and reciprocal hits');
}finally{
  for(const c of clients)c.socket.destroy();
}
