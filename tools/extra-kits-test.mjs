// Explicit local regression only. See docs/beta-readiness.md.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtemp, realpath, rm, writeFile } from 'node:fs/promises';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

const args = process.argv.slice(2);
if (!args.includes('--run')) {
  console.log('Usage: node tools/extra-kits-test.mjs [exe] --run [--boxing]');
  process.exit(0);
}
const fullBoxing = args.includes('--boxing');
const exe = await realpath(resolve(args.find(a => !a.startsWith('--')) ?? 'obsidian-0.28.exe'));
const listener = createServer();
listener.listen(0, '127.0.0.1');
await once(listener, 'listening');
const port = listener.address().port;
await new Promise(done => listener.close(done));
process.argv[2] = String(port);
process.argv[3] = '256';
const { join: connect, clients, until } = await import('./core.mjs');
const { observe, vi, floats } = await import('./items-test.mjs');

function login(name) {
  return connect(name, false, c => {
    observe(c);
    const inventory = c.onPacket;
    let sequence = 0;
    c.messages = [];
    c.onPacket = (id, data) => {
      inventory(id,data);
      if ([90,117,125].includes(id)) c.messages.push(data.toString('utf8').replaceAll(' §8┃ §f',' | ').replaceAll(' §8• §b',' · ').replace(/§[0-9a-fklmnor]/gi,''));
      if (id === 74) {
        let start = 0;
        while (data[start++] & 128) {}
        c.at = [0,8,16].map(i => data.readDoubleBE(start+i));
      }
      if (id === 61) c.menu = { window: data[0], title: data.toString('utf8') };
      if (id === 19 && data[0] === c.menu?.window) {
        let offset = 1;
        while (data[offset++] & 128) {}
        c.menu.size = data[offset];
        c.menu.state = data.subarray(1,offset);
      }
      if (id === 18 && data[0] === c.menu?.window) c.menu = undefined;
    };
    c.command = line => {
      const bytes = Buffer.from('obsidian ' + line);
      c.socket.write(c.packet(7, vi(bytes.length), bytes));
    };
    c.expect = text => until(() => c.messages.some(m => m.includes(text)), name + ' ' + text);
    c.useSecond = () => {
      c.socket.write(c.packet(54, Buffer.from([0,1])));
      c.socket.write(c.packet(67, vi(0), vi(++sequence), floats(0,0)));
    };
    c.closeMenu = () => {
      if (c.menu) c.socket.write(c.packet(19, vi(c.menu.window)));
      c.menu = undefined;
    };
  });
}

async function begin(a,b,kit) {
  for (const c of [a,b]) {
    c.closeMenu();
    c.messages.length = 0;
  }
  a.command('queue '+kit);
  await a.expect('Warteschlange: '+kit);
  a.command('queue status');
  await a.expect('Wartezeit');
  b.command('queue '+kit);
  await Promise.all([a.expect('Los!'), b.expect('Los!')]);
  for (const c of [a,b]) assert.equal(c.at[1], kit === 'sumo' ? 71 : 65);
}

async function finish(winner, loser, forfeit = true) {
  if (forfeit) loser.command('leave');
  await Promise.all([winner.expect('Du hast gewonnen'), loser.expect('Du hast verloren')]);
  await until(() => winner.at[1] === 92 && loser.at[1] === 92, 'lobby return');
}

function move(c,x,direction) {
  const pos = Buffer.alloc(33);
  pos.writeDoubleBE(x);
  pos.writeDoubleBE(c.at[1],8);
  pos.writeDoubleBE(c.at[2],16);
  pos.writeFloatBE(-90*direction,24);
  pos[32] = 1;
  c.socket.write(c.packet(31,pos));
}

async function approach(c) {
  const x = c.at[0];
  const direction = Math.sign(0.5-x);
  const distance = Math.abs(x-0.5)-1;
  const steps = Math.ceil(distance/0.2);
  for (let i=1; i<=steps; i++) {
    move(c, x+direction*distance*i/steps, direction);
    await delay(50);
  }
  await delay(200);
}

const cwd = await mkdtemp(join(tmpdir(), 'obsidian-extra-kits-'));
let server, closed, log = '';
try {
  // The protocol clients do not integrate velocity. Keep repeated strikes in reach.
  await writeFile(join(cwd, 'obsidian.toml'), [
    'port='+port, 'view_distance=5', '[combat]', 'horizontal=0.0', 'vertical=0.0',
    '[practice]', 'enabled=true', 'lobby=true', ''
  ].join('\n'));
  server = spawn(exe, [], { cwd, windowsHide:true });
  closed = once(server, 'close');
  for (const stream of [server.stdout,server.stderr]) stream.on('data', data => log += data);
  await until(() => log.includes('help for commands') || server.exitCode !== null, 'startup');
  assert.equal(server.exitCode,null);
  const a = await login('KitAster');
  const b = await login('KitBravo');
  a.command('season');
  await until(() => [...a.messages,a.menu?.title ?? ''].some(m => /Season|Saison/i.test(m)), 'season');
  a.closeMenu();
  a.command('queue ping 150');
  await a.expect('Ranked-Pinglimit: 150 ms');
  a.command('queue region eu');
  await a.expect('Ranked-Region: eu');
  b.command('queue region us');
  await b.expect('Ranked-Region: us');
  for (const c of [a,b]) {
    c.command('ranked classic');
    await c.expect('Warteschlange: classic (ranked)');
  }
  await delay(350);
  for (const c of [a,b]) {
    c.command('queue status');
    await c.expect('Wartezeit');
  }
  for (const c of [a,b]) {
    c.command('leave');
    await c.expect('Warteschlange verlassen');
  }
  console.log('PASS season, ping option and separate ranked regions');

  await begin(a,b,'soup');
  assert.equal(b.slots.filter(s => s?.item === 1084).length,35);
  await Promise.all([approach(a),approach(b)]);
  a.socket.write(a.hit(b));
  await until(() => b.hp.at(-1) < 20,'Soup damage');
  const wounded = b.hp.at(-1);
  b.useSecond();
  await until(() => b.slots[37]?.item === 1029 && b.hp.at(-1) === Math.min(20,wounded+7),'instant soup and bowl');
  await finish(a,b);
  a.closeMenu();
  a.command('result');
  await until(() => a.menu?.title.toLowerCase().includes('soup') && a.menu.size >= 54, 'Soup result menu');
  a.socket.write(a.packet(18,vi(a.menu.window),a.menu.state,Buffer.from([0,6,0,0,0,0])));
  await until(() => a.menu?.title.includes('KitBravo'), 'opponent inventory');
  console.log('PASS Soup, result menu and opponent inventory');

  await begin(a,b,'gapple');
  assert.equal(a.slots[37].item,1123);
  assert.equal(a.slots[37].count,64);
  a.useSecond();
  await until(() => a.slots[37]?.count === 63, 'eat one golden apple');
  await finish(a,b);
  console.log('PASS Gapple kit and consumption');

  await begin(a,b,'sumo');
  assert.deepEqual([a.at[0],b.at[0]].sort((x,y) => x-y),[-3.5,4.5]);
  assert([a,b].every(c => c.slots.every(s => !s?.count)), 'Sumo should be empty-handed');
  const x = b.at[0];
  const outward = Math.sign(x-0.5);
  for (let i=1; i<=26 && b.at[1] === 71; i++) {
    move(b,x+outward*i*0.2,outward);
    await delay(50);
  }
  await finish(a,b,false);
  console.log('PASS Sumo ring-out');

  await begin(a,b,'boxing');
  assert.equal(a.slots[36].item,1073);
  await Promise.all([approach(a),approach(b)]);
  const hpStart = b.hp.length;
  const hits = fullBoxing ? 100 : 3;
  for (let i=1; i<=hits; i++) {
    a.socket.write(a.hit(b));
    await delay(630);
    assert(!b.hp.slice(hpStart).some(h => h < 20), 'Boxing caused health damage');
    if (i < 100) assert.equal(b.at[1],65,'early Boxing end on strike '+i);
  }
  await finish(a,b,!fullBoxing);
  console.log(fullBoxing ? 'PASS Boxing ends on hit 100 without damage' : 'PASS Boxing damage immunity smoke test');

  for (const c of clients) c.left = true;
  server.stdin.write('obsidian stop\n');
  const timer = setTimeout(() => server.kill(), 10000);
  assert.equal((await closed.finally(() => clearTimeout(timer)))[0],0);
} catch (error) {
  console.error(log);
  for (const c of clients) console.error(c.id,c.at,c.menu?.title,c.messages.slice(-12));
  throw error;
} finally {
  for (const c of clients) c.socket.destroy();
  if (server?.pid && server.exitCode === null && server.signalCode === null) {
    server.kill();
    await closed;
  }
  await rm(cwd, { recursive:true, force:true, maxRetries:3 });
}
