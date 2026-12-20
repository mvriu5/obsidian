// node tools/practice-test.mjs [exe] — disposable Java 779 server and three clients.
import assert from 'node:assert/strict';
import { messageText } from './lab/codec.mjs';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtemp, realpath, rm, writeFile } from 'node:fs/promises';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { setTimeout as delay } from 'node:timers/promises';
import { join, resolve } from 'node:path';

const exe = await realpath(resolve(process.argv[2] ?? 'obsidian-0.30.exe'));
const listener = createServer();
listener.listen(0, '127.0.0.1');
await once(listener, 'listening');
const port = listener.address().port;
await new Promise(done => listener.close(done));
process.argv[2] = String(port);
process.argv[3] = '256';
const { join: connect, clients, until } = await import('./core.mjs');
const { observe, vi, floats, position } = await import('./items-test.mjs');

function login(name, identity) {
  return connect(name, false, c => {
    c.uuid = Buffer.alloc(16, identity);
    observe(c);
    const inventory = c.onPacket;
    c.messages = [];
    c.onPacket = (id, data) => {
      inventory(id, data);
      if ([90, 117, 125].includes(id)) c.messages.push(messageText(id, data));
      if (id === 74) {
        let start = 0;
        while (data[start++] & 128) {}
        c.at = [0, 8, 16].map(i => data.readDoubleBE(start + i));
      }
    };
    c.command = line => {
      const bytes = Buffer.from(line.startsWith('/') ? line.slice(1) : 'obsidian ' + line);
      c.socket.write(c.packet(7, vi(bytes.length), bytes));
    };
    c.expect = text => until(() => c.messages.some(m => m.includes(text)), name + ' ' + text);
  });
}

function clear(...players) {
  for (const c of players) c.messages.length = 0;
}

const sword = c => c.slots.some(s => s?.blocking);
const sees = (a, b) => a.peers.has(b.id) && b.peers.has(a.id);
const cwd = await mkdtemp(join(tmpdir(), 'obsidian-practice-'));
let server, closed, log = '';
try {
  await writeFile(join(cwd, 'obsidian.toml'), 'port=' + port + '\n[combat]\ndamage_scale=5.0\n[practice]\nenabled=true\n');
  server = spawn(exe, [], { cwd, windowsHide: true });
  closed = once(server, 'close');
  for (const s of [server.stdout, server.stderr]) s.on('data', data => log += data);
  await until(() => log.includes('help for commands') || server.exitCode !== null, 'startup');
  assert.equal(server.exitCode, null, 'server failed to start');

  const a = await login('CoreAster', 1);
  const b = await login('CoreBravo', 2);
  const lobby = await login('CoreCharlie', 3);
  await until(() => sees(a,b) && sees(a,lobby) && sees(b,lobby), 'lobby visibility');
  assert(!clients.some(sword), 'no automatic kit on login');
  server.stdin.write('obsidian give CoreAster stone 17\nobsidian give CoreBravo coal 9\n');
  await until(() => a.slots[36]?.count === 17 && b.slots[36]?.count === 9, 'personal items');
  const original = [a,b].map(c => structuredClone({ slots: c.slots, at: c.at }));
  async function restored(c, i) {
    await until(() => sees(c,lobby) && c.slots[36]?.count === original[i].slots[36].count, 'return to lobby');
    assert.deepEqual(c.slots, original[i].slots, 'inventory restored exactly');
    assert.deepEqual(c.at, original[i].at, 'position restored');
  }
  async function isolated() {
    await until(() => sees(a,b) && sword(a) && sword(b) && !lobby.peers.has(a.id)
      && !lobby.peers.has(b.id) && !a.peers.has(lobby.id) && !b.peers.has(lobby.id), 'private arena');
    assert.equal(Math.abs(a.at[0] - b.at[0]), 20, 'opposing spawn points');
    assert.equal(a.at[1], 65);
    assert.equal(b.at[1], 65);
    assert(!sword(lobby));
  }

  b.command('kits');
  await b.expect('classic | nodebuff | combo | builduhc');
  a.command('queue classic');
  await a.expect('Warteschlange: classic');
  b.command('queue nodebuff');
  await b.expect('Warteschlange: nodebuff');
  assert(!sword(a) && !sword(b), 'different queues must not match');
  b.command('leave');
  await b.expect('Warteschlange verlassen');
  clear(a,b);
  b.command('queue classic');
  await Promise.all([a.expect('Start in 3'), b.expect('Start in 3')]);
  const countdown = performance.now();
  await isolated();
  for (const c of [a,b]) assert.equal(c.slots[36].item, 1068, 'Classic iron sword');
  await Promise.all([a.expect('Los!'), b.expect('Los!')]);
  assert(performance.now() - countdown >= 2300, 'countdown skipped');
  a.command('leave');
  await Promise.all([a.expect('Du hast verloren'), b.expect('Du hast gewonnen')]);
  await Promise.all([restored(a,0), restored(b,1)]);
  console.log('PASS per-kit queues, countdown, arena isolation, forfeit and return');

  clear(a,b);
  a.command('queue classic');
  await a.expect('Warteschlange: classic');
  b.command('queue classic');
  await Promise.all([a.expect('Los!'), b.expect('Los!')]);
  await isolated();
  // Walk both players along the centre line to a two-block separation.
  const approach = async c => {
    const [x,y,z] = c.at;
    const direction = Math.sign(0.5 - x);
    for (let step = 1; step <= 45; step++) {
      const move = Buffer.alloc(33);
      move.writeDoubleBE(x + direction * step * 0.2);
      move.writeDoubleBE(y, 8);
      move.writeDoubleBE(z, 16);
      move.writeFloatBE(-90 * direction, 24);
      move[32] = 1;
      c.socket.write(c.packet(31, move));
      await delay(50);
    }
  };
  await Promise.all([approach(a), approach(b)]);
  const start = b.hp.length;
  for (let i = 0; i < 4 && !a.messages.some(m => m.includes('Du hast gewonnen')); i++) {
    a.socket.write(a.hit(b));
    await delay(650);
  }
  assert(b.hp.slice(start).some(hp => hp < 20), 'sword damage');
  await Promise.all([a.expect('Du hast gewonnen'), b.expect('Du hast verloren')]);
  await Promise.all([restored(a,0), restored(b,1)]);
  assert.equal(b.hp.at(-1), 20);
  console.log('PASS sword kill, automatic win and lobby restoration without manual respawn');

  clear(a,b);
  a.command('queue builduhc');
  await a.expect('Warteschlange: builduhc');
  b.command('queue builduhc');
  await Promise.all([a.expect('Start in 3'), b.expect('Start in 3')]);
  await isolated();
  const builder = a.at[0] > 0 ? a : b;
  const send = (id,...parts) => builder.socket.write(builder.packet(id,...parts));
  const select = slot => send(54,Buffer.from([0,slot]));
  const place = seq => send(66,vi(0),position(10,64,2),vi(1),floats(.5,1,.5),Buffer.alloc(2),vi(seq));
  assert.equal(builder.slots[44].name,'Golden Head');
  assert.equal(builder.slots[44].count,3);
  select(3);
  place(601);
  await until(()=>builder.acks.has(601),'countdown place rejected');
  assert.equal(builder.slots[39].count,64);
  await Promise.all([a.expect('Los!'), b.expect('Los!')]);
  place(602);
  await until(()=>builder.acks.has(602) && builder.slots[39].count===63,'BuildUHC block placement');
  select(6);
  send(41,vi(0),position(10,65,2),vi(2),vi(605));
  await delay(700);
  send(41,vi(3),position(10,65,2),vi(2),vi(606));
  await until(()=>builder.acks.has(606) && builder.slots[39].count===64,'mine cobblestone');
  select(4);
  send(67,vi(0),vi(608),floats(0,90));
  await until(()=>builder.slots[40].item===1151,'pour water');
  send(67,vi(0),vi(609),floats(0,90));
  await until(()=>builder.slots[40].item===1152,'collect water');
  select(5);
  send(67,vi(0),vi(610),floats(180,45));
  await until(()=>builder.slots[41].item===1151,'pour lava');
  a.command('leave');
  await Promise.all([restored(a,0),restored(b,1)]);
  console.log('PASS BuildUHC kit, countdown protection, placement, mining, water and lava and inventory rollback');

  async function challenge() {
    clear(a,b);
    a.command('/duel CoreBravo nodebuff');
    await Promise.all([a.expect('Herausforderung an CoreBravo'), b.expect('CoreAster fordert dich heraus')]);
    assert(b.messages.some(s => s.includes('[Annehmen]') && s.includes('[Ablehnen]')));
    assert(!lobby.messages.some(s => s.includes('CoreAster fordert dich heraus')));
  }
  await challenge();
  b.command('/duel deny CoreAster');
  await Promise.all([a.expect('abgelehnt'), b.expect('abgelehnt')]);
  assert(!sword(a) && !sword(b));
  await challenge();
  b.command('/accept CoreAster');
  await isolated();
  for (const c of [a,b]) {
    assert.equal(c.slots[36].item, 1073, 'NoDebuff diamond sword');
    assert(c.slots.some(s => s?.potion === 25), 'NoDebuff healing potions');
  }
  b.left = true;
  b.socket.destroy();
  await a.expect('Du hast gewonnen');
  await restored(a,0);
  const again = await login('CoreBravo', 2);
  await restored(again,1);
  console.log('PASS private challenge, denial, acceptance, NoDebuff and reconnect without kit leakage');
  server.stdin.write('obsidian stop\n');
  assert.equal((await closed)[0], 0);
} catch (error) {
  console.error(log);
  for (const c of clients) console.error(c.id, c.at, c.messages);
  throw error;
} finally {
  for (const c of clients) c.socket.destroy();
  if (server?.pid && server.exitCode === null && server.signalCode === null) {
    server.kill();
    await closed;
  }
  await rm(cwd, { recursive: true, force: true, maxRetries: 3 });
}
