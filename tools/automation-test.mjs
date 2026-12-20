// node tools/automation-test.mjs [exe] — two server lifetimes, one disposable world.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtemp, writeFile, rm } from 'node:fs/promises';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

const exe = resolve(process.argv[2] ?? 'obsidian-0.8.1.exe');
const reservation = createServer();
reservation.listen(0, '127.0.0.1');
await once(reservation, 'listening');
const port = reservation.address().port;
await new Promise(done => reservation.close(done));
process.argv[2] = String(port);
process.argv[3] = '256';
const { join: connect, clients, until } = await import('./core.mjs');
const { observe, vi, position, floats } = await import('./items-test.mjs');
const cwd = await mkdtemp(join(tmpdir(), 'obsidian-automation-'));
const left = [7,64,5], right = [8,64,5];
const lower = [10,64,7], hopper = [10,65,7], upper = [10,66,7];
const menu = 73;
let server, closed, log, client, window, sequence;

function decode(data) {
  let i = 1;
  function num() {
    let n = 0;
    for (let shift = 0; shift < 35; shift += 7) {
      const b = data.readUInt8(i++);
      n |= (b & 127) << shift;
      if (b < 128) return n;
    }
    throw Error('Oversized VarInt');
  }
  const state = num();
  const slots = Array.from({length: num()}, () => {
    const count = num();
    if (!count) return null;
    const item = num();
    const added = num();
    assert.equal(num(), 0, 'unexpected removed components');
    if (added) {
      assert.equal(added, 1);
      assert.equal(num(), 3, 'expected tool damage');
      num();
    }
    return {item, count};
  });
  assert.equal(num(), 0, 'unexpected cursor stack');
  assert.equal(i, data.length);
  return {state, slots};
}

async function start() {
  log = '';
  server = spawn(exe, [], {cwd, windowsHide: true});
  closed = once(server, 'close');
  for (const stream of [server.stdout, server.stderr]) stream.on('data', b => log += b);
  await until(() => log.includes('help for commands') || server.exitCode !== null, 'server start');
  assert.equal(server.exitCode, null, 'server exited');
  client = await connect('Automation', false, c => {
    c.uuid = Buffer.from('517e517a2570476ba90d1aa008b6098a', 'hex');
    observe(c);
    const inventory = c.onPacket;
    c.onPacket = (id, data) => {
      inventory(id, data);
      if (id === 61 && data[0] === menu) window = {kind: data[1]};
      if (id === 19 && data[0] === menu) Object.assign(window, decode(data));
    };
  });
  sequence = 0;
  await delay(100);
}

async function stop() {
  client.left = true;
  server.stdin.end('stop\n');
  const timer = setTimeout(() => server.kill(), 6000);
  const [code] = await closed.finally(() => clearTimeout(timer));
  assert.equal(code, 0, 'unclean stop');
  client.socket.destroy();
  clients.length = 0;
  server = undefined;
}

function send(id, ...parts) {
  client.socket.write(client.packet(id, ...parts));
}

async function give(name, item, count) {
  assert(!client.slots[36]?.count, 'first hotbar slot must be free');
  server.stdin.write('obsidian give Automation ' + name + ' ' + count + '\n');
  await until(() => client.slots[36]?.item === item && client.slots[36].count === count,
    'grant ' + name);
}

async function use(x,y,z) {
  send(66, vi(0), position(x,y,z), vi(1), floats(0.5,1,0.5), Buffer.alloc(2), vi(++sequence));
  await until(() => client.acks.has(sequence), 'interaction at ' + [x,y,z]);
}

async function place([x,y,z], isHopper = false) {
  await give(isHopper ? 'hopper' : 'chest', isHopper ? 857 : 416, 1);
  send(43, vi(32)); // Crouch so support blocks do not open their menu.
  await use(x,y-1,z);
  send(43, vi(0));
  await until(() => !client.slots[36]?.count, 'placement at ' + [x,y,z]);
}

async function open(cell, kind, size) {
  window = undefined;
  await use(...cell);
  await until(() => window?.slots, 'open container at ' + cell);
  assert.equal(window.kind, kind, 'wrong menu type at ' + cell);
  assert.equal(window.slots.length, size + 36, 'wrong menu size at ' + cell);
}

async function close() {
  const before = client.menus;
  send(19, vi(menu));
  await until(() => client.menus > before, 'close and refresh player inventory');
}

function storage() {
  return window.slots.slice(0,-36);
}

function count(item) {
  return storage().reduce((n,s) => n + (s?.item === item ? s.count : 0), 0);
}

async function deposit(slot, item, amount) {
  const hotbar = window.slots.length - 9;
  assert.deepEqual(window.slots[hotbar], {item, count: amount});
  assert.equal(window.slots[slot], null);
  // Number key 1 swaps the first hotbar stack into the chosen container slot.
  send(18, vi(menu), vi(window.state), Buffer.from([0,slot,0,2,0,0]));
  await until(() => !window.slots[hotbar] && window.slots[slot]?.item === item, 'deposit at ' + slot);
  assert.equal(window.slots[slot].count, amount);
}

async function checkPair() {
  for (const side of [left,right]) {
    await open(side,5,54);
    assert.deepEqual(storage()[0], {item:1, count:17});
    assert.deepEqual(storage()[53], {item:1033, count:29});
    assert.equal(storage().filter(Boolean).length, 2, 'missing or duplicated stack');
    await close();
  }
}

async function feed(amount) {
  await give('sand',100,amount);
  await open(upper,2,27);
  await deposit(0,100,amount);
  await close();
}

async function verifyTransfer(amount) {
  await open(lower,2,27);
  await until(() => count(100) >= amount, 'hopper output of ' + amount);
  assert.equal(count(100), amount);
  await close();
  for (const [pos, kind, size] of [[hopper,17,5],[upper,2,27]]) {
    await open(pos,kind,size);
    assert(!storage().some(Boolean), 'stack left behind at ' + pos);
    await close();
  }
}

async function checkLock() {
  // Place a redstone block on the north face of the hopper at (10,65,6).
  await give('redstone_block',849,1);
  send(43,vi(32));
  send(66,vi(0),position(...hopper),vi(2),floats(0.5,0.5,0),Buffer.alloc(2),vi(++sequence));
  send(43,vi(0));
  await until(() => client.acks.has(sequence) && !client.slots[36].count, 'redstone lock placement');
  await feed(3);
  await delay(1400); // Longer than three normal eight-tick transfer cycles.
  await open(upper,2,27);
  assert.equal(count(100),3,'powered hopper pulled an item');
  await close();
  await open(lower,2,27);
  assert.equal(count(100),12,'powered hopper pushed an item');
  await close();
  await give('diamond_pickaxe',1075,1);
  for (const action of [0,3]) {
    if (action === 3) await delay(800);
    send(41,vi(action),position(10,65,6),vi(4),vi(++sequence));
    await until(() => client.acks.has(sequence), 'redstone block mining');
  }
  await until(() => client.slots.some(s => s?.item === 849), 'recover redstone block');
  await verifyTransfer(15);
  console.log('PASS redstone block pauses transfer, mining resumes it without lost items');
}

try {
  await writeFile(join(cwd,'obsidian.toml'), 'port='+port+'\n[network]\ncompression=256\n[combat]\n');
  await start();
  await place(left);
  await place(right);
  await give('stone',1,17);
  await open(left,5,54);
  await deposit(0,1,17);
  await close();
  await give('coal',1033,29);
  await open(right,5,54);
  await deposit(53,1033,29);
  await close();
  await checkPair();
  console.log('PASS both halves of a 54-slot chest, distinct stacks in first and last slot');

  await place(lower);
  await place(hopper,true);
  await place(upper);
  await open(hopper,17,5);
  await close();
  await feed(4);
  await verifyTransfer(4);
  console.log('PASS 5-slot hopper pulls from above and pushes down, no residual stacks');

  // Restart during a second batch. The next process must finish the transfer.
  await feed(8);
  await stop();
  await start();
  await checkPair();
  await verifyTransfer(12);
  assert(!client.slots.some(s => s?.count), 'automation leaked items to the player');
  console.log('PASS double chest and hopper chain after restart, exact counts 17, 29 and 12');
  await checkLock();
  await stop();
} catch (error) {
  console.error(log);
  throw error;
} finally {
  for (const c of clients) c.socket.destroy();
  if (server?.pid && server.exitCode === null && server.signalCode === null) {
    server.kill();
    await closed;
  }
  await rm(cwd, {recursive:true, force:true, maxRetries:3});
}
