// node tools/velocity-test.mjs path/to/obsidian.exe
// Isolated Java 779 backend. A loopback TCP client plays the role of Velocity.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { createHmac, randomBytes } from 'node:crypto';
import { once } from 'node:events';
import { mkdtemp, realpath, rm, writeFile } from 'node:fs/promises';
import { createConnection, createServer } from 'node:net';
import { basename, dirname, join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

const binary = await realpath(resolve(process.argv[2] ?? 'target/debug/obsidian.exe'));
const host = '127.0.0.1';
const secret = randomBytes(32).toString('hex');
const reserve = createServer();
reserve.listen(0, host);
await once(reserve, 'listening');
const port = reserve.address().port;
await new Promise(done => reserve.close(done));

function vi(n) {
  const b = [];
  do {
    b.push((n & 127) | (n > 127 ? 128 : 0));
    n >>>= 7;
  } while (n);
  return Buffer.from(b);
}
const sized = b => Buffer.concat([vi(b.length), b]);
const text = s => sized(Buffer.from(s));

function integer(buffer) {
  let value = 0;
  for (let i = 0; i < buffer.length; i++) {
    assert(i < 5, 'Overlong VarInt');
    value |= (buffer[i] & 127) << (7 * i);
    if (buffer[i] < 128) return [value, i + 1];
  }
}

async function* frames(socket) {
  let rest = Buffer.alloc(0);
  for await (const chunk of socket) {
    rest = Buffer.concat([rest, chunk]);
    while (rest.length) {
      const header = integer(rest);
      if (!header) break;
      const [size, start] = header;
      assert(size > 0 && size <= 2097151);
      if (rest.length < start + size) break;
      const body = rest.subarray(start, start + size);
      rest = rest.subarray(start + size);
      const [id, width] = integer(body);
      yield [id, body.subarray(width)];
    }
  }
  assert.equal(rest.length, 0, 'Truncated frame');
}

async function login(valid) {
  const socket = createConnection({ host, port }).setNoDelay();
  const timeout = setTimeout(() => socket.destroy(Error('Login timeout')), 10000);
  const send = (id, ...body) => socket.write(sized(Buffer.concat([vi(id), ...body])));
  const stream = frames(socket);
  async function expect(id) {
    const { done, value } = await stream.next();
    assert(!done, 'Unexpected EOF before packet ' + id);
    assert.equal(value[0], id);
    return value[1];
  }
  try {
    const address = Buffer.alloc(2);
    address.writeUInt16BE(port);
    const name = text('ProxyPlayer');
    const claimed = randomBytes(16);
    const forwarded = randomBytes(16);
    assert(!claimed.equals(forwarded));
    send(0, vi(779), text(host), address, vi(2));
    send(0, name, claimed);

    const request = await expect(4);
    const [transaction, offset] = integer(request);
    assert(transaction >= 0);
    assert.deepEqual(request.subarray(offset), Buffer.concat([text('velocity:player_info'), vi(1)]));
    const profile = Buffer.concat([
      forwarded, name, vi(1), text('textures'), text('e30='), vi(1), text('fixture')
    ]);
    const payload = Buffer.concat([vi(1), text('192.0.2.10'), profile]);
    const mac = createHmac('sha256', secret).update(payload).digest();
    if (!valid) mac[0] ^= 1;
    send(2, vi(transaction), vi(1), mac, payload);
    if (!valid) {
      const reply = await stream.next();
      assert(reply.done || reply.value[0] === 0, 'Invalid HMAC was not rejected');
      return;
    }

    const success = await expect(2);
    assert.deepEqual(success.subarray(0, profile.length), profile);
    assert.equal(success.length, profile.length + 17, 'Session UUID and flags');
    assert.equal(success.at(-1), 0);
    send(3);
    await expect(13);
    const packs = await expect(15);
    assert.deepEqual(packs, Buffer.concat([vi(1), text('minecraft'), text('core'), text('26.4.1')]));
    send(7, packs);
    let configured = false, joined = false;
    for await (const [id, body] of stream) {
      if (!configured) {
        assert(id !== 2, 'Configuration disconnect');
        if (id === 3) {
          send(3);
          configured = true;
        }
      } else {
        assert(id !== 33, 'Play disconnect');
        if (id === 51) joined = true;
        if (id === 72) {
          assert(joined, 'Missing play login');
          assert.deepEqual(body, Buffer.concat([vi(13), vi(1), profile, vi(0), vi(1)]));
          return;
        }
      }
    }
    assert.fail('Missing forwarded player info');
  } finally {
    clearTimeout(timeout);
    socket.destroy();
  }
}

const root = await realpath('.');
const cwd = await mkdtemp(join(root, '.velocity-test-'));
let server, closed;
try {
  await writeFile(join(cwd, 'obsidian.toml'), `port = ${port}
local_admin = false
[network]
bind = "127.0.0.1"
online_mode = false
compression = -1
[combat]
`);
  server = spawn(binary, [], {
    cwd, windowsHide: true, stdio: ['pipe', 'pipe', 'inherit'],
    env: { ...process.env, OBSIDIAN_VELOCITY_SECRET: secret }
  });
  server.stdin.on('error', () => {});
  closed = once(server, 'close');
  let log = '';
  server.stdout.on('data', chunk => { log += chunk; });
  const deadline = Date.now() + 10000;
  while (!log.includes('Velocity modern v1')) {
    assert(server.exitCode === null && Date.now() < deadline, 'Velocity backend failed to start');
    await delay(50);
  }
  assert(log.includes(host + ':' + port));
  await login(false);
  await login(true);
  console.log('PASS: Velocity v1 rejected wrong HMAC, accepted valid forwarding and preserved UUID and properties in play');
} finally {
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
    assert(dirname(path) === root && basename(path).startsWith('.velocity-test-'));
    await rm(path, { recursive: true, maxRetries: 3 });
  }
}
