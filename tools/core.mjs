// node tools/core.mjs [port] [expected threshold or off] — neutral, local offline server.
import { pathToFileURL } from 'node:url';
import { inflateSync, deflateSync } from 'node:zlib';
import assert from 'node:assert/strict';
import { createConnection } from 'node:net';
import { randomBytes } from 'node:crypto';
import { setTimeout as delay } from 'node:timers/promises';

const port = Number(process.argv[2] ?? 25565);
const host = '127.0.0.1';
export const clients = [];

function vi(n) {
  const bytes = [];
  do {
    const b = n & 127;
    n >>>= 7;
    bytes.push(n ? b | 128 : b);
  } while (n);
  return Buffer.from(bytes);
}

function parse(b) {
  let value = 0;
  for (let i = 0; i < b.length; i++) {
    assert(i < 5, 'Oversized frame or ID');
    value |= (b[i] & 127) << (7 * i);
    if (b[i] < 128) return [value, i + 1];
  }
}

const sized = b => Buffer.concat([vi(b.length), b]);
const str = s => sized(Buffer.from(s));
function packet(threshold, id, ...fields) {
  const b = Buffer.concat([vi(id), ...fields]);
  if (threshold === undefined) return sized(b);
  return sized(b.length < threshold ? Buffer.concat([vi(0), b]) :
    Buffer.concat([vi(b.length), deflateSync(b)]));
}

function unpack(c, body) {
  if (c.threshold === undefined) return body;
  const [size, width] = parse(body);
  const bytes = body.subarray(width);
  if (!size) {
    assert(bytes.length < c.threshold, 'Uncompressed packet above threshold');
    return bytes;
  }
  assert(size >= c.threshold && size <= 2097151, 'Invalid compressed size');
  const raw = inflateSync(bytes, { maxOutputLength: size });
  assert.equal(raw.length, size);
  c.compressed++;
  return raw;
}
const vanilla = Buffer.concat([vi(1), str('minecraft'), str('core'), str('26.4.1')]);

export async function until(test, label) {
  const deadline = Date.now() + 10000;
  for (;;) {
    for (const c of clients) if (!c.left && c.error) throw c.error;
    if (test()) return;
    if (Date.now() > deadline) throw Error('Timed out waiting for ' + label);
    await delay(10);
  }
}

export async function join(name, sword = false, initialize) {
  const socket = createConnection({ port, host }).setNoDelay();
  const c = { socket, hp: [], impulses: 0, chunks: new Set(), peers: new Set(), teleports: 0, compressed: 0 };
  clients.push(c);
  initialize?.(c); // Observe the initial inventory and terrain overlays as they arrive.
  c.packet = (...args) => packet(c.threshold, ...args);
  c.hit = target => c.packet(1, vi(target.id));
  const send = (...args) => socket.write(c.packet(...args));
  let state = 'login', packs = false, teleported = false, pendingThreshold;
  function receive(id, data) {
    if (state === 'login') {
      if (id === 3) {
        assert.equal(pendingThreshold, undefined, 'Repeated compression negotiation');
        [pendingThreshold] = parse(data);
        return;
      }
      if (process.argv[3] !== undefined) {
        const expected = process.argv[3] === 'off' ? undefined : Number(process.argv[3]);
        assert.equal(pendingThreshold, expected, 'Unexpected compression threshold');
      }
      assert.equal(id, 2, 'Expected offline login success for ' + name);
      assert.equal(data.at(-1), pendingThreshold === undefined ? 0 : 2, 'Login options flags');
      state = 'configuration';
      send(3);
      c.threshold = pendingThreshold;
    } else if (state === 'configuration') {
      if (id === 15) {
        assert.deepEqual(data, vanilla);
        packs = true;
        send(7, vanilla);
      } else if (id === 3) {
        assert(packs, 'No vanilla pack negotiation');
        state = 'play';
        send(3);
      } else if (id === 4) send(4, data);
      else if (id === 2) throw Error('Configuration disconnect');
    } else {
      c.onPacket?.(id,data);
      switch (id) {
        case 1: c.peers.add(parse(data)[0]); break;
        case 79: {
          let [count, i] = parse(data);
          while (count-- > 0) {
            const [entity, length] = parse(data.subarray(i));
            c.peers.delete(entity);
            i += length;
          }
          break;
        }
        case 21: {
          const [, width] = parse(data.subarray(1));
          const index = 1 + width;
          if (data[0] === 0 && data.readInt16BE(index) === 36 && data[index + 2] === 1) {
            c.sword = parse(data.subarray(index + 3))[0] === 1073;
          }
          break;
        }
        case 33: throw Error('Play disconnect');
        case 46: send(28, data); break;
        case 47: c.chunks.add(data.subarray(0, 8).toString('hex')); break;
        case 51: c.id = data.readInt32BE(); break;
        case 74: {
          // Absolute teleport: VarInt, XYZ, velocity XYZ, yaw/pitch, relative flags.
          const [ticket, offset] = parse(data);
          assert.equal(data.length, offset + 60);
          assert.equal(data.readInt32BE(offset + 56), 0);
          const ack = Buffer.concat([vi(ticket), data.subarray(offset, offset+24),
            data.subarray(offset+48, offset+56)]);
          if (clients[0] === c && ticket === 1 && name === 'CoreAlpha') {
            // Captured from Java 26.4.1 ServerboundAcceptTeleportationPacket.STREAM_CODEC.
            const vanilla = Buffer.from('0140200000000000004050000000000000401b0000000000000000000000000000','hex');
            assert.deepEqual(ack, vanilla);
            send(0, vanilla);
          } else send(0, ack);
          teleported = true;
          c.teleports++;
          break;
        }
        case 104: {
          const [target, offset] = parse(data);
          if (target === c.id && data.subarray(offset).some(n => n !== 0)) {
            c.impulses++;
            const v = data.subarray(offset);
            const packed = BigInt(v.readUInt16LE()) | BigInt(v.readUInt32BE(2)) << 16n;
            const scale = (v[0] & 3) + ((v[0] & 4) ? 4 * parse(v.subarray(6))[0] : 0);
            c.velocity = [3n,18n,33n].map(n => (Number(packed >> n & 32767n)/16383-1)*scale);
          }
          break;
        }
        case 107: c.hp.push(data.readFloatBE()); break;
        case 124: c.lastSwing = parse(data)[0]; break;
      }
    }
  }

  let pending = Buffer.alloc(0);
  socket.on('error', e => { c.error = e; });
  socket.on('close', () => { c.error ??= Error(name + ' closed in ' + state); });
  socket.on('data', b => {
    try {
      pending = Buffer.concat([pending, b]);
      for (;;) {
        const header = parse(pending);
        if (!header) return;
        const [length, offset] = header;
        assert(length > 0 && length <= 2097151);
        if (pending.length < offset + length) return;
        const body = unpack(c, pending.subarray(offset, offset + length));
        pending = pending.subarray(offset + length);
        const [id, width] = parse(body);
        receive(id, body.subarray(width));
      }
    } catch (e) {
      c.error = e;
      socket.destroy();
    }
  });
  const p = Buffer.alloc(2);
  p.writeUInt16BE(port);
  send(0, vi(779), str(host), p, vi(2));
  send(0, str(name), c.uuid ?? randomBytes(16));
  await until(() => teleported && c.id !== undefined && (!sword || c.sword) && c.chunks.size >= 49,
    name + ' world join');
  if (c.threshold <= 256) assert(c.compressed >= 49, 'Expected compressed chunk frames');
  send(44);
  return c;
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const a = await join('CoreAlpha');
    const b = await join('CoreBravo');
    const c = await join('CoreCharlie');
    assert.equal(new Set(clients.map(player => player.id)).size, 3);
    await until(() => clients.every(viewer => clients.every(player =>
      player === viewer || viewer.peers.has(player.id))), 'mutual player visibility');
    await delay(100);
    for (const player of clients) {
      assert(!player.sword, 'Unexpected starter sword in neutral world');
      assert.equal(player.chunks.size, 49);
    }
    const before = b.teleports;
    a.socket.write(a.packet(46));
    await until(()=>b.lastSwing===a.id,'empty punch packet and swing broadcast');
    a.socket.write(a.hit(b));
    await until(() => b.hp.at(-1) === 19 && b.impulses > 0, 'unarmed hit');
    const near = (x,y) => assert(Math.abs(x-y)<0.0001, x+' vs '+y);
    near(b.velocity[1],0.4);
    near(b.velocity[2],0.4);
    const count=b.impulses;
    a.socket.write(Buffer.concat([a.hit(b),a.hit(b)]));
    await delay(80);
    assert.equal(b.impulses,count,'repeated knockback inside damage window');
    assert.equal(b.hp.at(-1),19);
    c.left = true;
    c.socket.destroy();
    await until(() => !a.peers.has(c.id) && !b.peers.has(c.id), 'despawn on disconnect');
    await delay(600);
    assert.equal(b.teleports, before, 'Disconnect teleported a remaining player');
    assert.equal(b.hp.at(-1), 19, 'Disconnect reset player health');
    const look = Buffer.alloc(9);
    look.writeFloatBE(90);
    look[8]=1;
    a.socket.write(Buffer.concat([a.packet(32,look), a.hit(b)]));
    await delay(80);
    assert.equal(b.hp.at(-1),19,'sideways miss was accepted');
    look.writeFloatBE(5);
    a.socket.write(Buffer.concat([a.packet(32,look),a.packet(42,vi(a.id),vi(1),vi(0)),a.hit(b)]));
    await until(() => b.hp.at(-1) === 18 && b.impulses === count+1, 'sprint hit');
    near(b.velocity[0],-Math.sin(5*Math.PI/180)*0.5);
    near(b.velocity[1],0.5);
    near(b.velocity[2],0.4+Math.cos(5*Math.PI/180)*0.5);
    await delay(600);
    a.socket.write(a.hit(b));
    await until(()=>b.hp.at(-1)===17 && b.impulses===count+2,'sprint reset');
    near(b.velocity[0],0);
    near(b.velocity[2],0.4);
    console.log('PASS: miss, hit immunity, directional sprint knockback and reset');
    console.log('PASS: 3 clients, no kit, 49 chunks, despawn, 20 → 19 → 18 → 17 HP, compression', a.threshold ?? 'off');
  } finally {
    for (const client of clients) client.socket.destroy();
  }
}

