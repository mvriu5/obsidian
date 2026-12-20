// Run via verify-server.mjs with a fresh test-only access list.
import assert from 'node:assert/strict';
import { clients, join, until } from './core.mjs';

function watch(c) {
  const lines = [];
  c.onPacket = (id, data) => {
    if (id !== 125) return;
    assert.equal(data[0], 8);
    const end = 3 + data.readUInt16BE(1);
    assert.equal(end + 1, data.length);
    lines.push(data.toString('utf8', 3, end).replace(/^§d§l◆ §8┃ /,'').replaceAll(' §8┃ §f',' | ').replace(/§[0-9a-fklmnor]/gi,''));
  };
  return {
    lines,
    async command(command, expected) {
      const start = lines.length;
      const b = Buffer.from('obsidian ' + command);
      assert(b.length < 128);
      c.socket.write(c.packet(7, Buffer.from([b.length]), b));
      const reply = () => lines.slice(start).find(line => expected.test(line));
      await until(reply, 'reply to ' + command);
      console.log(command, '=>', reply());
    },
  };
}

async function rejected(name) {
  const index = clients.length;
  try {
    await assert.rejects(join(name), /Play disconnect/);
  } finally {
    const client = clients[index];
    client.left = true;
    client.socket.destroy();
  }
}

try {
  const a = await join('CoreAlpha');
  const admin = watch(a);
  const b = await join('CoreBravo');
  const peer = watch(b);
  await until(() => a.peers.has(b.id) && b.peers.has(a.id), 'initial visibility');
  await admin.command('version', /obsidian/i);
  await admin.command('performance', /tps|mspt/i);
  await admin.command('worlds', /\bworld\b/i);
  await admin.command('entities', /entit|player/i);
  await admin.command('plugins', /plugin|none/i);
  for (const name of ['movement', 'damage', 'packets']) {
    await peer.command('debug ' + name, /permission/i);
    await admin.command('debug ' + name, new RegExp(name, 'i'));
    await admin.command('debug ' + name, new RegExp(name, 'i'));
  }
  await peer.command('reload', /permission/i);
  const text = 'Hallo Obsidian!';
  const message = Buffer.from(text);
  // Java 779: timestamp, salt, absent signature, empty last-seen update.
  const tail = Buffer.alloc(22);
  tail.writeBigInt64BE(BigInt(Date.now()));
  a.socket.write(a.packet(9, Buffer.from([message.length]), message, tail));
  await until(() => [admin, peer].every(view => view.lines.includes('<CoreAlpha> ' + text)),
    'chat echo with server-assigned sender');
  await rejected('CoreDenied');
  await rejected('CoreOutside');
  assert.equal(a.peers.size, 1);
  await peer.command('ping', /\d+\s*ms/i);
  console.log('PASS: operator and player commands, chat, whitelist and ban');
} finally {
  for (const c of clients) c.socket.destroy();
}
