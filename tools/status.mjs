// Usage: node tools/status.mjs [host] [port] [expected-protocol]
// Probes the Java Edition server list protocol, without logging in.
import { randomBytes } from 'node:crypto';
import { createConnection } from 'node:net';
import { performance } from 'node:perf_hooks';
import { strict as assert } from 'node:assert';

function varInt(value) {
  const bytes = [];
  do {
    const low = value & 127;
    value >>>= 7;
    bytes.push(value ? low | 128 : low);
  } while (value);
  return Buffer.from(bytes);
}

function packet(id, ...fields) {
  const body = Buffer.concat([varInt(id), ...fields]);
  return Buffer.concat([varInt(body.length), body]);
}

// Reads fixed byte counts across arbitrary TCP chunk boundaries.
function reader(stream) {
  const chunks = stream[Symbol.asyncIterator]();
  let rest = Buffer.alloc(0);
  async function read(count) {
    const bytes = Buffer.alloc(count);
    for (let offset = 0; offset < count;) {
      if (!rest.length) {
        const next = await chunks.next();
        if (next.done) throw new Error('Connection closed before complete response');
        rest = next.value;
      }
      const copied = rest.copy(bytes, offset);
      rest = rest.subarray(copied);
      offset += copied;
    }
    return bytes;
  }
  async function integer() {
    let value = 0;
    for (let i = 0; i < 5; i++) {
      const byte = (await read(1))[0];
      if (i === 4 && byte > 7) throw new Error('Invalid nonnegative VarInt');
      value |= (byte & 127) << (7 * i);
      if (byte < 128) return value;
    }
  }
  return { read, integer };
}

async function probe([host = '127.0.0.1', portArg = '25565', expected, ...extra]) {
  const port = Number(portArg);
  const protocol = expected === undefined ? -1 : Number(expected);
  const address = Buffer.from(host);
  assert(address.length && address.length <= 255, 'Invalid host');
  assert(Number.isInteger(port) && port > 0 && port <= 65535, 'Invalid port');
  assert(!extra.length && (expected === undefined ||
    (/^\d+$/.test(expected) && protocol <= 0x7fffffff)), 'Invalid expected protocol or extra arguments');
  const portBytes = Buffer.alloc(2);
  portBytes.writeUInt16BE(port);
  const socket = createConnection({ host, port });
  const timeout = setTimeout(() => socket.destroy(new Error('Status timeout after 10s')), 10000);
  try {
    const { read, integer } = reader(socket);
    socket.write(packet(0, varInt(protocol), varInt(address.length), address, portBytes, varInt(1)));
    socket.write(packet(0));
    const frame = await integer();
    assert(frame > 1 && frame <= 131072, 'Invalid status frame size');
    assert.equal(await integer(), 0, 'Expected status packet');
    const length = await integer();
    assert.equal(frame, 1 + varInt(length).length + length, 'Inconsistent status length');
    const status = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(await read(length)));
    assert(typeof status.version?.name === 'string' && Number.isInteger(status.version.protocol),
      'Invalid server version');
    if (expected !== undefined && status.version.protocol !== protocol) {
      throw new Error(`Expected protocol ${protocol}, received ${status.version.protocol}`);
    }
    for (const key of ['online', 'max']) {
      assert(Number.isInteger(status.players?.[key]) && status.players[key] >= 0,
        `Invalid player count: ${key}`);
    }
    const nonce = randomBytes(8);
    const start = performance.now();
    socket.write(packet(1, nonce));
    assert.equal(await integer(), 9, 'Invalid pong frame size');
    assert.equal(await integer(), 1, 'Expected pong packet');
    assert(nonce.equals(await read(8)), 'Wrong pong payload');
    console.log(JSON.stringify({ host, port, ...status.version, online: status.players.online,
      max: status.players.max, pingMs: Math.round(performance.now() - start) }));
  } finally {
    clearTimeout(timeout);
    socket.destroy();
  }
}

probe(process.argv.slice(2)).catch(error => {
  console.error('Status check failed:', error.message);
  process.exitCode = 1;
});
