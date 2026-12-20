// node tools/load.mjs PORT THRESHOLD CLIENTS SECONDS
// For an otherwise empty, private, offline loopback instance only.
import assert from 'node:assert/strict';
import { messageText } from './lab/codec.mjs';
import { performance } from 'node:perf_hooks';
import { setTimeout as delay } from 'node:timers/promises';
import { clients, join, until } from './core.mjs';

const count = Number(process.argv[4] ?? 4);
const seconds = Number(process.argv[5] ?? 10);
assert(Number.isInteger(count) && count >= 2 && count <= 16, 'Expected 2–16 clients');
assert(Number.isInteger(seconds) && seconds >= 2 && seconds <= 300, 'Expected 2–300 seconds');

const samples = [];
function sample() {
  const c = clients[0];
  const command = Buffer.from('obsidian stats');
  c.socket.write(c.packet(7, Buffer.from([command.length]), command));
}
const joined = performance.now();
try {
  for (let i = 0; i < count; i++) {
    const c = await join('Load' + i);
    c.motion = c.swings = 0;
    c.onPacket = (id, data) => {
      if ([36,55,56,58].includes(id)) c.motion++;
      if (id === 124) c.swings++;
      if (id === 125 && i === 0) {
        const text = messageText(id, data);
        if (/TPS/i.test(text)) samples.push(text);
      }
    };
  }
  await until(() => clients.every(c => c.peers.size >= count - 1), 'peer visibility');
  const start = performance.now();
  const before = clients.map(c => c.socket.bytesRead);
  let rounds = 0;
  for (const c of clients) {
    assert.equal(c.peers.size, count - 1, 'Expected isolated server');
    c.motion = c.swings = 0;
  }
  // Never catch up in bursts. A slow test host lowers the reported send rate.
  do {
    for (const [i, c] of clients.entries()) {
      if (c.error) throw c.error;
      const rot = Buffer.alloc(9);
      rot.writeFloatBE((rounds * 4 + i * 31) % 360);
      rot.writeFloatBE(Math.sin(rounds / 12) * 20, 4);
      rot[8] = 1;
      c.socket.write(c.packet(32, rot));
      if (rounds % 20 === 0) c.socket.write(c.packet(46));
      if (i === 0 && rounds % 100 === 60) sample();
      assert(c.socket.writableLength < 65536, 'Client send queue stalled');
    }
    rounds++;
    await delay(50);
  } while (performance.now() - start < seconds * 1000);
  const elapsed = (performance.now() - start) / 1000;
  const previous = samples.length;
  sample();
  await until(() => samples.length > previous && clients.every(c => c.motion && c.swings),
    'stats and movement/swing fan-out');
  const readBytes = clients.reduce((sum, c, i) => sum + c.socket.bytesRead - before[i], 0);
  console.log(JSON.stringify({
    clients: count, joinMs: Math.round(start - joined), seconds: +elapsed.toFixed(2),
    rotationsSent: rounds * count, rotationsPerClientPerSecond: +(rounds / elapsed).toFixed(2),
    movementReceived: clients.reduce((n, c) => n + c.motion, 0), readBytes, samples
  }));
  for (const c of clients) {
    assert.equal(c.peers.size, count - 1, 'Lost a peer under load');
    assert.equal(c.teleports, 1, 'Unexpected correction');
  }
  for (const c of clients.slice(1)) {
    c.left = true;
    c.socket.destroy();
  }
  await until(() => clients[0].peers.size === 0, 'despawns after load');
} finally {
  for (const c of clients) c.socket.destroy();
}
