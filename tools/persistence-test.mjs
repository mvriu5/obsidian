// node tools/persistence-test.mjs [path to Obsidian executable]
// Own both server lifetimes. No account, external network or existing worlds required.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

const exe = resolve(process.argv[2] ?? 'obsidian-0.8.1.exe');
const reservation = createServer();
reservation.listen(0, '127.0.0.1');
await once(reservation, 'listening');
const port = reservation.address().port;
reservation.close();
await once(reservation, 'close');
// The shared client reads these arguments at import time.
process.argv[2] = String(port);
process.argv[3] = '256';
const { join: connect, clients, until } = await import('./core.mjs');
const { observe } = await import('./items-test.mjs');
const folder = mkdtempSync(join(tmpdir(), 'obsidian-persistence-'));
const profiles = join(folder, 'worlds', 'players');
const owner = 'PersistAlpha';
const uuid = '9d01a425077b41fc868546c7110e4901';
const stranger = '2a5be9e10ccc4010b3e90d4f1d62902d';
let child, closed, log;

async function start() {
  log = '';
  child = spawn(exe, [], { cwd: folder, windowsHide: true });
  closed = once(child, 'close');
  child.stdout.on('data', d => log += d);
  child.stderr.on('data', d => log += d);
  for (let i=0; i<300 && !log.includes('help for commands') && child.exitCode === null; i++) {
    await delay(25);
  }
  assert(log.includes('help for commands'), 'failed to start Obsidian');
}

async function stop() {
  for (const c of clients) c.left = true;
  child.stdin.write('stop\n');
  const timer = setTimeout(() => child.kill(), 6000);
  const [code] = await closed.finally(() => clearTimeout(timer));
  assert.equal(code, 0, 'unclean stop');
  for (const c of clients) c.socket.destroy();
  clients.length = 0;
  child = undefined;
}

async function login(name, identity) {
  const c = await connect(name, false, client => {
    client.uuid = Buffer.from(identity, 'hex');
    observe(client);
    const inventory = client.onPacket;
    client.onPacket = (id, body) => {
      inventory(id, body);
      if (id===74 && body[0]===1) client.spawn = [
        body.readDoubleBE(1),body.readDoubleBE(9),body.readDoubleBE(17),
        body.readFloatBE(49),body.readFloatBE(53)
      ];
      if (id === 106) {
        // For the 0 and 7 XP cases, both level and total are one-byte VarInts.
        assert.equal(body.length, 6);
        client.xp = [body.readFloatBE(0), body[4], body[5]];
      }
    };
  });
  await until(() => c.slots[36] && c.slots[45], 'initial player inventory');
  return c;
}

async function leave(c) {
  const before = log.length;
  c.left = true;
  c.socket.destroy();
  await until(() => log.slice(before).includes('- ' + owner), 'server removing old session');
}

function empty(c) {
  assert(!c.slots.some(s => s?.count), 'another player received the saved inventory');
  assert.deepEqual(c.xp ?? [0,0,0], [0,0,0], 'another player received saved XP');
}

async function verify(c, stones) {
  await until(() => c.slots[36]?.item === 1073 && c.xp?.[2] === 7, 'sword and XP restoration');
  assert.deepEqual(c.xp, [0,1,7]);
  assert.equal(c.slots[36].enchants[33], 2);
  assert.equal(c.slots[36].damage, 2);
  assert.equal(c.slots[37].item, 1);
  assert.equal(c.slots[37].count, stones);
  assert.equal(c.slots.filter(s => s?.count).length, 2, 'duplicated stack');
}

try {
  mkdirSync(join(folder, 'plugins'));
  writeFileSync(join(folder, 'obsidian.toml'), [
    'port = ' + port, 'local_admin = false', '[network]', 'bind = "127.0.0.1"',
    'online_mode = false', 'compression = 256', '[combat]', ''
  ].join('\n'));
  await start();
  const a = await login(owner, uuid);
  const b = await login('PersistBravo', stranger);
  empty(a);
  empty(b);
  await until(() => a.peers.has(b.id) && b.peers.has(a.id), 'mutual spawn');
  b.socket.write(b.packet(46));
  await until(() => a.lastSwing === b.id, 'both ready');
  for (const cmd of ['give '+owner+' diamond_sword', 'give '+owner+' stone 17',
    'enchant '+owner+' sharpness 2']) child.stdin.write('obsidian ' + cmd + '\n');
  await until(() => a.slots[36]?.enchants?.[33] === 2 && a.slots[37]?.count === 17, 'console equipment');
  a.socket.write(a.hit(b));
  await until(() => b.hp.at(-1) === 9.5, 'first melee hit');
  await delay(650);
  a.socket.write(a.hit(b));
  await until(() => b.hp.at(-1) === 0, 'lethal hit');
  await verify(a, 17);
  empty(b);
  await leave(a);
  const again = await login(owner, uuid);
  await verify(again, 17);
  console.log('PASS disconnect/reconnect, stacks, durability, Sharpness II and 7 XP');

  // Change inventory *after* reconnect so a stale disconnect snapshot cannot pass.
  child.stdin.write('obsidian give ' + owner + ' stone 6\n');
  await until(() => again.slots[37]?.count === 23, 'merged stack before shutdown');
  await stop();
  assert(readdirSync(profiles, {withFileTypes: true}).some(f => f.isFile() && !f.name.endsWith('.tmp')),
    'no finalized files in worlds/players');
  await start();
  const impostor = await login(owner, stranger);
  empty(impostor);
  await leave(impostor);
  const restored = await login(owner, uuid);
  await verify(restored, 23);
  const victim = await login('PersistBravo', stranger);
  empty(victim);
  assert.equal(victim.hp.at(-1),20,'death should not be persisted as zero HP');
  restored.socket.write(restored.hit(victim));
  await until(()=>victim.hp.at(-1)===9.5,'wounded survivor');
  const movement=Buffer.alloc(33);
  movement.writeDoubleBE(8.15);
  movement.writeDoubleBE(64,8);
  movement.writeDoubleBE(9.25,16);
  movement.writeFloatBE(168,24);
  movement.writeFloatBE(-12,28);
  movement[32]=1;
  victim.socket.write(Buffer.concat([victim.packet(31,movement),victim.packet(46)]));
  await until(()=>restored.lastSwing===victim.id,'position delivered before save');
  await stop();
  console.log('PASS restart with active player, latest inventory, XP and same-name UUID isolation');
  const file=join(profiles,'local-'+uuid+'-'+owner.toLowerCase()+'.json');
  writeFileSync(file,'{"incomplete":');
  await start();
  const survivor=await login('PersistBravo', stranger);
  assert.equal(survivor.hp.at(-1),9.5,'prior health restored');
  assert.deepEqual(survivor.spawn,[8.15,64,9.25,168,-12],'safe position and look restored');
  await assert.rejects(login(owner,uuid),/Play disconnect|closed in play/);
  await stop();
  assert(log.includes('Cannot load player '+owner));
  assert.equal(readFileSync(file,'utf8'),'{"incomplete":');
  console.log('PASS health after restart and corrupted file preserved');
} catch (error) {
  console.error(log);
  throw error;
} finally {
  for (const c of clients) c.socket.destroy();
  if (child && child.exitCode === null && child.signalCode === null && child.pid) {
    child.kill();
    await closed;
  }
  rmSync(folder, {recursive: true, force: true, maxRetries: 3});
}
