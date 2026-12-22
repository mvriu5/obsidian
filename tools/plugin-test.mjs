// node tools/plugin-test.mjs target/debug/obsidian.exe
// Temporary server, two offline Java clients and the real welcome plugin.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { copyFile, mkdir, mkdtemp, realpath, rm, writeFile } from 'node:fs/promises';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { basename, dirname, join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

const binary = await realpath(resolve(process.argv[2] ?? 'target/debug/obsidian.exe'));
const listener = createServer();
listener.listen(0, '127.0.0.1');
await once(listener, 'listening');
const port = listener.address().port;
await new Promise(done => listener.close(done));
process.argv[2] = String(port);
process.argv[3] = '256';
const { join: connect, clients, until } = await import('./core.mjs');
const { observe, vi } = await import('./items-test.mjs');

const fixture = `(module
  (import "obsidian" "register" (func $register (param i32 i32 i32 i32) (result i32)))
  (import "obsidian" "ui" (func $ui (param i32 i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "uitest")
  (data (i32.const 16) "Probe|stone")
  (data (i32.const 32) "Guide|9|64|8")
  (data (i32.const 48) "7")
  (data (i32.const 64) "Clicked")
  (data (i32.const 80) "Sidebar|One")
  (data (i32.const 96) "Boss|0.5")
  (func $init (drop (call $register (i32.const 0) (i32.const 6) (i32.const 1) (i32.const 0))))
  (start $init)
  (func (export "obsidian_event") (param $kind i32) (param i32 i32 i32) (result i32)
    (if (i32.eq (local.get $kind) (i32.const 10)) (then
      (drop (call $ui (i32.const 4) (i32.const 80) (i32.const 11)))
      (drop (call $ui (i32.const 5) (i32.const 96) (i32.const 8)))
      (drop (call $ui (i32.const 6) (i32.const 16) (i32.const 11)))
      (drop (call $ui (i32.const 8) (i32.const 48) (i32.const 1)))
      (drop (call $ui (i32.const 9) (i32.const 32) (i32.const 12)))))
    (if (i32.eq (local.get $kind) (i32.const 17)) (then
      (drop (call $ui (i32.const 1) (i32.const 64) (i32.const 7)))))
    i32.const 0))`;

function watch(c) {
  observe(c);
  const normal = c.onPacket;
  const seen = new Map();
  c.saw = (id, value) => (seen.get(id) ?? []).some(b => b.includes(value));
  c.onPacket = (id, data) => {
    normal(id, data);
    if ([10, 18, 21, 61, 70, 85, 90, 106, 109, 117, 125].includes(id)) {
      if (!seen.has(id)) seen.set(id, []);
      seen.get(id).push(data);
    }
  };
  c.command = s => {
    const b = Buffer.from('obsidian ' + s);
    c.socket.write(c.packet(7, vi(b.length), b));
  };
}

async function exercise(server) {
  const a = await connect('CoreAlpha', false, watch);
  const b = await connect('CoreBravo', false, watch);
  await until(() => a.saw(90, 'Willkommen!') && b.saw(90, 'Willkommen!'), 'welcome timers');
  b.command('welcome PrivateEcho');
  await until(() => b.saw(125, 'PrivateEcho'), 'plugin arguments');
  assert(!a.saw(125, 'PrivateEcho'));
  b.command('staffdemo');
  await until(() => b.saw(125, 'Berechtigung'), 'non-operator rejection');
  a.command('staffdemo');
  await until(() => a.saw(117, 'Team'), 'operator title');
  assert(!b.saw(117, 'Team'));

  b.command('uitest');
  await until(() => b.saw(109, 'Sidebar') && b.saw(10, 'Boss') && b.saw(61, 'Probe')
    && b.saw(21, Buffer.from([72, 0, 0, 0, 1])) && b.saw(106, Buffer.from([0, 0, 0, 0, 1, 7]))
    && b.peers.size === 2, 'sidebar, boss, GUI, XP and visible NPC');
  assert.equal(a.peers.size, 1);
  assert(!a.saw(61, 'Probe') && !a.saw(109, 'Sidebar') && !a.saw(10, 'Boss'));
  b.socket.write(b.packet(18, Buffer.from([72, 0, 0, 0, 0, 0, 0, 0])));
  await until(() => b.saw(18, vi(72)) && b.saw(125, 'Clicked'), 'plugin GUI click event');
  server.stdin.write('give CoreAlpha diamond_sword\n');
  await until(() => a.slots[36]?.item === 1073, 'console sword grant');
  for (const hp of [12, 4, 0]) {
    a.socket.write(a.hit(b));
    await until(() => b.hp.at(-1) === hp, 'sword hit to ' + hp + ' HP');
    if (hp) await delay(600);
  }
  await until(() => b.saw(70, 'CoreAlpha'), 'death message');
  assert(!b.saw(85, 'minecraft:overworld'), 'Premature respawn');
  const menus = b.menus, teleports = b.teleports;
  b.socket.write(b.packet(12, vi(0)));
  await until(() => b.saw(85, 'minecraft:overworld') && b.hp.at(-1) === 20
    && b.menus > menus && b.teleports > teleports && b.peers.size === 1,
  'respawn, position, HP, inventory and NPC removal');
  assert(b.peers.has(a.id));
  assert(b.slots.every(stack => !stack.count), 'GUI leaked an item');
  console.log('PASS: plugin timers, permissions, private UI, GUI click, NPC, sword kill and respawn');
}

const root = await realpath(tmpdir());
const cwd = await mkdtemp(join(root, 'obsidian-plugin-'));
let server, closed;
try {
  const plugins = join(cwd, 'plugins');
  await mkdir(plugins);
  await copyFile(new URL('../plugins/welcome.wat.example', import.meta.url), join(plugins, 'welcome.wat'));
  await writeFile(join(plugins, 'welcome.wat.toml'), 'delay = 10\n');
  await writeFile(join(plugins, 'fixture.wat'), fixture);
  await writeFile(join(cwd, 'obsidian.toml'), `port = ${port}
operators = ["CoreAlpha"]
[network]
bind = "127.0.0.1"
online_mode = false
compression = 256
[combat]
`);
  server = spawn(binary, [], { cwd, windowsHide: true, stdio: ['pipe', 'pipe', 'inherit'] });
  server.stdin.on('error', () => {});
  closed = once(server, 'close');
  let banner = '';
  server.stdout.on('data', chunk => {
    if (banner.length < 8192) banner += chunk;
    process.stdout.write(chunk);
  });
  await until(() => {
    assert.equal(server.exitCode, null, 'Server exited before startup');
    return banner.includes('127.0.0.1:' + port);
  }, 'isolated server startup');
  await exercise(server);
} finally {
  for (const c of clients) c.socket.destroy();
  try {
    if (server) {
      server.stdin.end('stop\n');
      const timer = setTimeout(() => server.kill(), 5000);
      try {
        assert.equal((await closed)[0], 0, 'Server shutdown');
      } finally {
        clearTimeout(timer);
      }
    }
  } finally {
    const path = await realpath(cwd);
    assert(dirname(path) === root && basename(path).startsWith('obsidian-plugin-'));
    await rm(path, { recursive: true, maxRetries: 3 });
  }
}
