// node tools/crash-test.mjs [exe] — kill a disposable server without warning
// and check what the next start still knows. No account or existing world needed.
import assert from 'node:assert/strict';
import { messageText } from './lab/codec.mjs';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { existsSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

const exe = resolve(process.argv[2] ?? 'obsidian-0.30.exe');
async function freePort() {
  const s = createServer();
  s.listen(0, '127.0.0.1');
  await once(s, 'listening');
  const { port } = s.address();
  await new Promise(done => s.close(done));
  return port;
}
const port = await freePort();
let web = await freePort();
while (web === port) web = await freePort();
// The shared client reads these arguments at import time.
process.argv[2] = String(port);
process.argv[3] = '256';
const { join: connect, clients, until } = await import('./core.mjs');
const { observe, vi } = await import('./items-test.mjs');

const cwd = mkdtempSync(join(tmpdir(), 'obsidian-crash-'));
const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => !k.toUpperCase().startsWith('OBSIDIAN_')));
const [NAME, RIVAL] = ['CrashAlpha', 'CrashBravo'];
let server, closed, log = '';

async function start() {
  log = '';
  server = spawn(exe, [], { cwd, env, windowsHide: true });
  closed = once(server, 'close');
  server.stdin.on('error', () => {});
  for (const s of [server.stdout, server.stderr]) s.on('data', d => log += d);
  await until(() => log.includes('help for commands') || server.exitCode !== null, 'startup');
  assert.equal(server.exitCode, null, 'server did not start after the crash');
}
// SIGKILL on Unix and TerminateProcess on Windows. No shutdown code runs.
async function crash() {
  for (const c of clients) c.left = true;
  server.kill('SIGKILL');
  await closed;
  for (const c of clients) c.socket.destroy();
  clients.length = 0;
}
const say = line => server.stdin.write('obsidian ' + line + '\n');
async function login(name, identity) {
  const c = await connect(name, false, c => {
    c.uuid = Buffer.alloc(16, identity);
    observe(c);
    const inventory = c.onPacket;
    c.messages = [];
    c.onPacket = (id, data) => {
      inventory(id, data);
      if ([90, 117, 125].includes(id)) c.messages.push(messageText(id, data));
    };
    c.command = line => {
      const bytes = Buffer.from(line);
      c.socket.write(c.packet(7, vi(bytes.length), bytes));
    };
    c.expect = text => until(() => c.messages.some(m => m.includes(text)), name + ' ' + text);
  });
  await until(() => c.slots[36] && c.slots[45], 'inventory');
  return c;
}
const sword = c => c.slots.some(s => s?.blocking);
const stones = c => c.slots[36]?.count ?? 0;
async function save(c, count) {
  say('give ' + NAME + ' stone 1');
  await until(() => stones(c) === count, 'stone ' + count);
  say('save');
}
async function fight(a, b, kit) {
  a.messages.length = b.messages.length = 0;
  a.command('duel ' + RIVAL + ' ' + kit);
  await b.expect(NAME + ' fordert dich heraus');
  b.command('accept ' + NAME);
  await Promise.all([a.expect('Los!'), b.expect('Los!')]);
}
async function state() {
  const res = await fetch('http://127.0.0.1:' + web + '/api/state');
  assert(res.ok, 'dashboard');
  return res.json();
}

try {
  writeFileSync(join(cwd, 'obsidian.toml'), [
    'port=' + port, 'local_admin=false', '[network]', 'bind="127.0.0.1"', 'online_mode=false',
    'compression=256', 'dashboard_port=' + web, '[practice]', 'enabled=true', '[combat]', ''
  ].join('\n'));
  await start();
  let a = await login(NAME, 1), b = await login(RIVAL, 2);
  await save(a, 1);
  await until(() => log.includes('Saved') || log.includes('saved'), 'first save');

  // A crash in the middle of a match.
  await fight(a, b, 'classic');
  assert(sword(a) && sword(b), 'match kit');
  // Replays are checkpointed every five seconds.
  const replays = join(cwd, 'worlds', 'replays');
  const partial = () => existsSync(replays) && readdirSync(replays).some(f => f.endsWith('.partial'));
  await until(partial, 'replay checkpoint');
  await crash();
  await start();
  a = await login(NAME, 1);
  b = await login(RIVAL, 2);
  assert(!sword(a) && !sword(b), 'match kit leaked into the saved inventory');
  assert.equal(stones(a), 1, 'personal inventory');
  assert.equal(a.hp.at(-1), 20);
  let replay;
  for (let i = 0; i < 40 && !replay; i++) {
    replay = (await state()).replays.find(r => r.partial);
    if (!replay) await delay(100);
  }
  assert(replay?.players.includes(NAME) && replay.ticks >= 100, 'interrupted replay is missing');
  console.log('PASS crash during a match keeps the inventory and ' + replay.ticks / 20 + ' s of the replay');

  // A crash directly after the result was announced.
  await fight(a, b, 'classic');
  a.command('leave');
  await Promise.all([a.expect(' Elo'), b.expect(' Elo')]);
  await crash();
  await start();
  a = await login(NAME, 1);
  a.command('history');
  await a.expect('Verlauf · ' + NAME);
  await until(() => a.messages.some(m => m.includes(RIVAL)), 'committed result after crash');
  console.log('PASS an announced result survives a crash');

  // Kill at different moments while a save is being written.
  let expected = stones(a);
  for (const pause of [0, 3, 8, 15, 30]) {
    const before = expected;
    await save(a, ++expected);
    await delay(pause);
    await crash();
    await start();
    assert(!/Cannot load|corrupt|invalid/i.test(log), log);
    a = await login(NAME, 1);
    assert([before, expected].includes(stones(a)), 'damaged profile: ' + stones(a));
    expected = stones(a);
  }
  console.log('PASS five crashes while saving leave a complete old or new profile');

  say('ban ' + RIVAL);
  await until(() => existsSync(join(cwd, 'access.toml')), 'ban file');
  await crash();
  await start();
  await assert.rejects(login(RIVAL, 2));
  console.log('PASS a ban survives a crash');
  for (const c of clients) c.left = true;
  server.stdin.write('stop\n');
  assert.equal((await closed)[0], 0, 'clean stop');
} catch (error) {
  console.error(log);
  for (const c of clients) console.error(c.id, c.messages);
  throw error;
} finally {
  for (const c of clients) { c.left = true; c.socket.destroy(); }
  if (server?.pid && server.exitCode === null && server.signalCode === null) {
    server.kill();
    await closed;
  }
  rmSync(cwd, { recursive: true, force: true, maxRetries: 5 });
}
