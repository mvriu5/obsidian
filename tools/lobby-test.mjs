// node tools/lobby-test.mjs [exe] — two Java clients and a disposable Practice lobby.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtemp, readFile, realpath, rm, writeFile } from 'node:fs/promises';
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
      if ([90, 117, 125].includes(id)) c.messages.push(data.toString('utf8').replaceAll(' §8┃ §f',' | ').replaceAll(' §8• §b',' · ').replace(/§[0-9a-fklmnor]/gi,''));
      if (id === 74) {
        let start = 0;
        while (data[start++] & 128) {}
        c.at = [0, 8, 16].map(i => data.readDoubleBE(start + i));
      }
    };
    c.command = line => {
      const bytes = Buffer.from('obsidian ' + line);
      c.socket.write(c.packet(7, vi(bytes.length), bytes));
    };
    c.expect = text => until(() => c.messages.some(m => m.includes(text)), name + ' ' + text);
  });
}

const spawnPoint = [0.5, 92, -17.5];
const cwd = await mkdtemp(join(tmpdir(), 'obsidian-lobby-'));
let server, closed, log;

async function start() {
  log = '';
  server = spawn(exe, [], { cwd, windowsHide: true });
  closed = once(server, 'close');
  for (const s of [server.stdout, server.stderr]) s.on('data', data => log += data);
  await until(() => log.includes('help for commands') || server.exitCode !== null, 'startup');
  assert.equal(server.exitCode, null, 'server failed to start');
}

async function stop() {
  for (const c of clients) c.left = true;
  server.stdin.write('obsidian stop\n');
  const timeout = setTimeout(() => server.kill(), 10000);
  const [code] = await closed.finally(() => clearTimeout(timeout));
  assert.equal(code, 0, 'clean shutdown');
  for (const c of clients) c.socket.destroy();
  clients.length = 0;
  const save = JSON.parse(await readFile(join(cwd, 'worlds', 'obsidian.json'), 'utf8'));
  assert(!Object.hasOwn(save.blocks, 'lobby'), 'generated lobby blocks should not persist');
}

async function checkLobby(a, b) {
  await until(() => a.peers.has(b.id) && b.peers.has(a.id), 'mutual lobby visibility');
  for (const c of [a,b]) {
    assert.deepEqual(c.at, spawnPoint, 'central lobby spawn');
    assert.equal(c.hp.at(-1), 20);
    assert(!c.slots.some((s,i) => s?.blocking && !((i===36 && s.name==='§bUnranked') || (i===37 && s.name==='§6Ranked'))), 'no duel kit in lobby');
    assert.equal(c.slots[37]?.name,'§6Ranked');
    assert.equal(c.slots[40]?.name,'§dPractice • Menü');
  }
  const offset = log.length;
  server.stdin.write('obsidian list\n');
  await until(() => ['CoreAster', 'CoreBravo'].every(name =>
    log.slice(offset).includes(name + ' world=lobby ')), 'both players in lobby');
}

async function walk(c, fromZ, step) {
  for (let i = 1; i <= 10; i++) {
    const move = Buffer.alloc(25);
    move.writeDoubleBE(0.5);
    move.writeDoubleBE(92, 8);
    move.writeDoubleBE(fromZ + step * i, 16);
    move[24] = 1;
    c.socket.write(c.packet(30, move));
    await delay(50);
  }
}

try {
  await writeFile(join(cwd, 'obsidian.toml'), 'port=' + port + '\nview_distance=5\n[combat]\n[practice]\nenabled=true\nlobby=true\n');
  await start();
  const a = await login('CoreAster', 1);
  const b = await login('CoreBravo', 2);
  await checkLobby(a,b);
  server.stdin.write('obsidian give CoreAster stone 17\nobsidian give CoreBravo coal 9\n');
  await until(() => a.slots[36]?.count === 17 && b.slots[36]?.count === 9, 'personal items');
  const original = structuredClone([a.slots,b.slots]);

  await walk(b, -17.5, 0.2);
  const hp = b.hp.length;
  a.socket.write(a.packet(32, floats(0,0), vi(1)));
  a.socket.write(a.hit(b));
  await delay(250);
  assert(!b.hp.slice(hp).some(value => value < 20), 'lobby PvP damage');
  assert.equal(b.impulses, 0, 'lobby knockback');
  await walk(b, -15.5, -0.2);

  const cell = position(0,92,-16);
  const inventory = a.onPacket;
  let corrected = false;
  a.onPacket = (id, data) => {
    inventory(id, data);
    if (id === 9 && data.subarray(0,8).equals(cell)) {
      assert.equal(data[8], 0, 'lobby placement should restore air');
      corrected = true;
    }
  };
  a.socket.write(a.packet(66, vi(0), position(0,91,-16), vi(1), floats(.5,1,.5), Buffer.alloc(2), vi(501)));
  await until(() => a.acks.has(501) && corrected, 'protected lobby placement');
  assert.deepEqual(a.slots, original[0], 'denied placement did not consume stone');
  console.log('PASS lobby spawn, visibility, PvP and building protection');

  a.command('queue classic');
  await a.expect('Warteschlange: classic');
  b.command('queue classic');
  await until(() => [a,b].every(c => c.at[1] === 65 && c.slots[36]?.item === 1068), 'Classic match');
  await Promise.all([a.expect('Los!'),b.expect('Los!')]);
  a.command('leave');
  await Promise.all([a.expect('Du hast verloren'), b.expect('Du hast gewonnen')]);
  await until(() => a.at[1] === 92 && b.at[1] === 92 && a.slots[36]?.count === 17 && b.slots[36]?.count === 9, 'lobby return');
  await checkLobby(a,b);
  assert.deepEqual([a.slots,b.slots], original);
  console.log('PASS lobby to Classic and back with original inventories');

  // Stop while away from spawn. Rejoining a generated lobby must use its central spawn.
  await walk(b, -17.5, 0.2);
  await stop();
  await start();
  const again = await login('CoreAster', 1);
  const other = await login('CoreBravo', 2);
  await checkLobby(again,other);
  assert.deepEqual([again.slots,other.slots], original, 'saved lobby inventories');
  await stop();
  console.log('PASS lobby restart, central spawn, inventory persistence and no saved lobby edits');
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
