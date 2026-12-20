// node tools/verify-server.mjs target/debug/obsidian.exe [clients] [seconds]
// No reads or changes to the project's real config, plugins, or access list.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtemp, realpath, rm, writeFile } from 'node:fs/promises';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { basename, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { setTimeout as delay } from 'node:timers/promises';

const binary = await realpath(resolve(process.argv[2] ?? 'target/debug/obsidian.exe'));
const count = Number(process.argv[3] ?? 4);
const seconds = Number(process.argv[4] ?? 10);
assert(Number.isInteger(count) && count >= 2 && count <= 16, 'Expected 2–16 clients');
assert(Number.isInteger(seconds) && seconds >= 2 && seconds <= 300, 'Expected 2–300 seconds');
const probe = createServer();
probe.listen(0, '127.0.0.1');
await once(probe, 'listening');
const port = probe.address().port;
await new Promise(done => probe.close(done));
const root = await realpath(tmpdir());
const cwd = await mkdtemp(join(root, 'obsidian-verify-'));
const options = { cwd, windowsHide: true };
let server, closed, test;
const interrupt = () => {
  test?.kill();
  server?.kill();
};
process.once('SIGINT', interrupt);
process.once('SIGTERM', interrupt);
async function run(file, ...args) {
  const script = fileURLToPath(new URL(file, import.meta.url));
  test = spawn(process.execPath, [script, String(port), '256', ...args], {
    ...options, stdio: 'inherit', timeout: (seconds + 90) * 1000
  });
  const [code, signal] = await once(test, 'close');
  test = undefined;
  assert.equal(code, 0, file + ' failed: ' + (signal ?? code));
}
try {
  // The explicit ban must take precedence even when that name is whitelisted.
  const names = ['CoreAlpha', 'CoreBravo', 'CoreDenied', ...Array.from({ length: count }, (_, i) => 'Load' + i)];
  await writeFile(join(cwd, 'obsidian.toml'), `port = ${port}
operators = ["CoreAlpha"]
[network]
bind = "127.0.0.1"
online_mode = false
compression = 256
max_players = 16
[combat]
[instances.world]
radius = 1024
`);
  await writeFile(join(cwd, 'access.toml'), `enabled = true
whitelist = ${JSON.stringify(names)}
banned = ["CoreDenied"]
`);
  server = spawn(binary, [], { ...options, stdio: ['pipe', 'pipe', 'inherit'] });
  server.stdin.on('error', () => {});
  closed = once(server, 'close');
  let banner = '';
  server.stdout.on('data', data => {
    process.stdout.write(data);
    if (banner.length < 8192) banner += data;
  });
  const deadline = Date.now() + 15000;
  while (!banner.includes('127.0.0.1:' + port)) {
    assert(server.exitCode === null && Date.now() < deadline, 'Server did not start');
    await delay(50);
  }
  await run('verify04.mjs');
  await delay(250);
  await run('load.mjs', String(count), String(seconds));
} finally {
  try {
    if (server) {
      server.stdin.end('stop\n');
      const timer = setTimeout(() => server.kill(), 5000);
      try {
        const [code] = await closed;
        assert.equal(code, 0, 'Expected clean server shutdown');
      } finally {
        clearTimeout(timer);
      }
    }
  } finally {
    const path = await realpath(cwd);
    assert(dirname(path) === root && basename(path).startsWith('obsidian-verify-'));
    await rm(path, { recursive: true, maxRetries: 3 });
  }
}
