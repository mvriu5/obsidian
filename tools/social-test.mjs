// node tools/social-test.mjs [exe] — Practice menus, parties and ranked matches on a temporary server.
import assert from 'node:assert/strict';
import { messageText } from './lab/codec.mjs';
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { readdir, mkdtemp, realpath, rm, writeFile } from 'node:fs/promises';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

const exe = await realpath(resolve(process.argv[2] ?? 'obsidian-0.30.exe'));
const listener = createServer();
listener.listen(0, '127.0.0.1');
await once(listener, 'listening');
const port = listener.address().port;
await new Promise(done => listener.close(done));
process.argv[2] = String(port);
process.argv[3] = '256';
const { join: connect, clients, until } = await import('./core.mjs');
const { vi, floats, observe } = await import('./items-test.mjs');

function readInt(data, offset = 0) {
  let n = 0;
  for (let shift = 0; shift < 35; shift += 7) {
    const b = data.readUInt8(offset++);
    n |= (b & 127) << shift;
    if (b < 128) return [n,offset];
  }
  throw Error('Bad VarInt');
}

function login(name, identity) {
  return connect(name, false, c => {
    c.uuid = Buffer.alloc(16, identity);
    observe(c);
    const inventory=c.onPacket;
    c.messages = [];
    let sequence = 0;
    c.onPacket = (id, data) => {
      inventory(id,data);
      if ([90, 117, 125].includes(id)) c.messages.push(messageText(id, data));
      if (id === 74) {
        const [,start] = readInt(data);
        c.at = [0,8,16].map(i => data.readDoubleBE(start+i));
      }
      if (id === 61) {
        const [window] = readInt(data);
        c.menu = { window, title: data.toString('utf8') };
      } else if (id === 19 && c.menu) {
        const [window,offset] = readInt(data);
        if (window !== c.menu.window) return;
        const [state, start] = readInt(data,offset);
        const [size] = readInt(data,start);
        Object.assign(c.menu, { state, size });
      } else if (id === 18 && c.menu?.window === readInt(data)[0]) {
        c.menu = undefined;
      }
    };
    c.command = line => {
      const bytes = Buffer.from('obsidian ' + line);
      c.socket.write(c.packet(7, vi(bytes.length), bytes));
    };
    c.expect = text => until(() => c.messages.some(m => m.includes(text)), name + ' ' + text);
    c.use = slot => {
      c.socket.write(c.packet(54, Buffer.from([0,slot])));
      c.socket.write(c.packet(67, vi(0), vi(++sequence), floats(0,0)));
    };
    c.click = async slot => {
      const {window,state}=c.menu;
      c.socket.write(c.packet(18, vi(window), vi(state), Buffer.from([0,slot,0,0,0,0])));
      await until(() => c.menu?.state !== state,'editor changed');
    };
    c.choose = async (hotbar, slot) => {
      // Without a hotbar slot, open the overview through its command.
      c.menu = undefined;
      if (hotbar === null) c.command('menu');
      else c.use(hotbar);
      await until(() => c.menu?.state !== undefined, name + ' menu on hotbar ' + hotbar);
      const { window, state, size } = c.menu;
      assert(window >= 80 && window <= 119, 'unexpected Practice window ' + window);
      assert(size > slot);
      // A real left-click includes the current container revision and empty predictions.
      c.socket.write(c.packet(18, vi(window), vi(state), Buffer.from([0,slot,0,0,0,0])));
    };
  });
}

function clear(...players) {
  for (const c of players) c.messages.length = 0;
}

const cwd = await mkdtemp(join(tmpdir(), 'obsidian-social-'));
let server, closed, log;
async function start(directory = cwd) {
  log = '';
  server = spawn(exe, [], { cwd:directory, windowsHide: true });
  closed = once(server, 'close');
  for (const s of [server.stdout, server.stderr]) s.on('data', data => log += data);
  await until(() => log.includes('help for commands') || server.exitCode !== null, 'startup');
  assert.equal(server.exitCode, null, 'server failed to start');
}

async function stop() {
  for (const c of clients) c.left = true;
  server.stdin.write('obsidian stop\n');
  const timeout = setTimeout(() => server.kill(), 10000);
  const [code] = await closed.finally(() => clearTimeout(timeout));
  assert.equal(code, 0, 'clean shutdown');
  for (const c of clients) c.socket.destroy();
  clients.length = 0;
}

async function fight(a,b) {
  await until(() => a.at[1] === 65 && b.at[1] === 65 && a.peers.has(b.id) && b.peers.has(a.id), 'arena');
  await Promise.all([a.expect('Los!'), b.expect('Los!')]);
}

async function forfeit(loser, winner) {
  clear(loser,winner);
  loser.command('leave');
  await Promise.all([loser.expect('Du hast verloren'), winner.expect('Du hast gewonnen')]);
  await until(() => loser.at[1] === 92 && winner.at[1] === 92, 'both back in lobby');
}

async function ranking(a) {
  clear(a);
  a.command('profile');
  await a.expect('Profil');
  await a.expect('1016 Elo');
  clear(a);
  a.command('history');
  await a.expect('Verlauf');
  await a.expect('Ranked gegen CoreBravo');
  await a.expect('+16 Elo');
  clear(a);
  a.command('top classic');
  await a.expect('#1 CoreAster');
  await a.expect('#2 CoreBravo');
  await a.expect('984 Elo');
}

try {
  await writeFile(join(cwd, 'obsidian.toml'), 'port=' + port + '\n[combat]\n[practice]\nenabled=true\nlobby=true\n');
  await start();
  const a = await login('CoreAster', 1);
  const b = await login('CoreBravo', 2);
  const c = await login('CoreCedar', 3);
  await until(() => c.peers.has(a.id) && c.peers.has(b.id), 'lobby visibility');
  c.command('hide');
  await c.expect('Spieler ausgeblendet');
  await until(() => !c.peers.has(a.id) && !c.peers.has(b.id), 'players hidden');
  assert(a.peers.has(b.id), 'other players unaffected');
  await c.choose(null,22);
  await c.expect('Spieler sichtbar');
  await until(() => c.peers.has(a.id) && c.peers.has(b.id), 'players restored');
  console.log('PASS lobby visibility toggle using command and menu');

  clear(a,b,c);
  a.command('editor classic');
  await a.expect('Öffne dein Inventar');
  // The draft uses the player's own inventory window. Swap the first two
  // hotbar slots and walk to save.
  for (const slot of [36,37]) {
    const state = a.state;
    a.socket.write(a.packet(18, vi(0), vi(state), Buffer.from([0,slot,0,0,0,0])));
    await until(() => a.state !== state,'layout click ' + slot);
  }
  const step = Buffer.alloc(25);
  [.5,92,-17.1].forEach((n,i) => step.writeDoubleBE(n,i*8));
  step[24] = 1;
  a.socket.write(a.packet(30, step));
  await a.expect('Kit-Layout gespeichert');
  await a.choose(1,10);
  await a.expect('Warteschlange: classic (ranked)');
  await b.choose(1,10);
  await fight(a,b);
  assert.equal(a.slots[37].item,1068,'custom layout places sword in second slot');
  assert.equal(b.slots[36].item,1068,'other player keeps default kit');
  console.log('PASS saved kit layout applied to its owner');
  assert(!c.peers.has(a.id) && !c.peers.has(b.id), 'isolated arena');
  c.command('spectate CoreAster');
  await c.expect('Zuschauer');
  await until(() => c.peers.has(a.id) && c.peers.has(b.id), 'spectator sees both fighters');
  c.command('leave');
  await until(() => c.at[1] === 92 && !c.peers.has(a.id) && !c.peers.has(b.id), 'stop spectating');
  await forfeit(b,a);
  await ranking(a);
  console.log('PASS ranked Classic via menus, spectating, profile, history and leaderboard');

  clear(a,b);
  await a.choose(null,19);
  await b.expect('fordert dich heraus');
  b.command('accept CoreAster');
  await fight(a,b);
  await forfeit(a,b);
  await ranking(a);
  console.log('PASS rematch via menus and unchanged ranked Elo after an unranked loss');

  clear(a,b);
  a.command('party invite CoreBravo');
  await b.expect('Party');
  b.command('party accept');
  await a.expect('beigetreten');
  a.command('party split classic');
  await fight(a,b);
  await forfeit(a,b);
  b.command('party leave');
  await b.expect('Party verlassen');
  console.log('PASS invite, join, party split, forfeit and party leave');

  const d=await login('CoreDelta',4);
  clear(a,b,c,d);
  a.command('party invite CoreBravo');
  await b.expect('Party');
  b.command('party accept');
  await a.expect('beigetreten');
  c.command('party invite CoreDelta');
  await d.expect('Party');
  d.command('party accept');
  await c.expect('beigetreten');
  clear(a,b,c,d);
  a.command('party 2v2 classic');
  await a.expect('(2v2)');
  c.command('party 2v2 classic');
  await Promise.all([fight(a,c),fight(b,d)]);
  d.command('leave');
  await d.expect('Ausgeschieden');
  await until(() => !a.peers.has(d.id) && d.peers.has(a.id),'eliminated spectator');
  c.command('leave');
  await Promise.all([a.expect('Du hast gewonnen'), b.expect('Du hast gewonnen')]);
  await until(() => [a,b,c,d].every(p => p.at[1] === 92),'all four back in lobby');
  console.log('PASS 2v2 queue, elimination, spectator visibility and team result');
  clear(a,b);
  b.command('party leave');
  await b.expect('Party verlassen');
  clear(a,b);
  a.command('ranked combo');
  await a.expect('Warteschlange: combo');
  b.command('ranked combo');
  // Recent opponents only meet again after 20 seconds in the ranked queue.
  await delay(15000);
  assert(a.at[1] === 92 && b.at[1] === 92, 'recent opponents matched too early');
  await fight(a,b);
  b.left = true;
  b.socket.destroy();
  await a.expect('Du hast gewonnen');
  await until(() => a.at[1] === 92, 'disconnect returns winner to lobby');
  clear(a);
  a.command('profile');
  await a.expect('combo | 1016 Elo');
  console.log('PASS disconnect awarded one ranked victory');
  await stop();
  const snapshots = await readdir(join(cwd, 'backups'));
  const snapshot = join(cwd,'backups',snapshots.sort().at(-1));
  const restore = new URL('./restore.mjs',import.meta.url);
  const {fileURLToPath} = await import('node:url');
  execFileSync(process.execPath,[fileURLToPath(restore),'--verify',snapshot]);
  execFileSync(process.execPath,[fileURLToPath(restore),snapshot,join(cwd,'recovered')]);
  console.log('PASS snapshot verification and restore');
  await start(join(cwd, 'recovered'));
  const again = await login('CoreAster', 1);
  await ranking(again);
  await stop();
  console.log('PASS ranked results and match history survived restart');
} catch (error) {
  console.error(log);
  for (const c of clients) console.error(c.id, c.at, c.menu, c.messages.slice(-12));
  throw error;
} finally {
  for (const c of clients) c.socket.destroy();
  if (server?.pid && server.exitCode === null && server.signalCode === null) {
    server.kill();
    await closed;
  }
  await rm(cwd, { recursive: true, force: true, maxRetries: 3 });
}
