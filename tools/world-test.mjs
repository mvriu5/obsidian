// check.mjs runs these phases in separate processes with the same disposable world.
import assert from 'node:assert/strict';
import { setTimeout as delay } from 'node:timers/promises';
import { clients, join, until } from './core.mjs';
import { floats, observe, position, stone, vi } from './items-test.mjs';

const phase = process.argv[4];
assert(['write','read'].includes(phase), 'expected write or read phase');
assert(process.send, 'run using tools/check.mjs to provide the isolated server console');

async function crafting(a) {
  const click = async (slot, button = 0, mode = 0, state = a.state) => {
    const before = a.menus;
    a.socket.write(a.packet(18, vi(0), vi(state), Buffer.from([0, slot, button, mode, 0, 0])));
    await until(() => a.menus > before, 'inventory resync after click ' + slot);
  };
  const count = item => a.slots.slice(9).reduce((n,s) => n + (s.item === item ? s.count : 0), 0);
  const find = item => {
    const slot = a.slots.findIndex((s,i) => i >= 9 && s.item === item);
    assert(slot >= 9, 'missing item ' + item);
    return slot;
  };
  const log = 175, planks = 75, table = 417, stick = 1083;
  process.send('give CoreAlpha oak_log 2');
  await until(() => count(log) === 2, 'two oak logs');
  await click(find(log));
  assert.equal(a.cursor.count, 2);
  const stale = a.state;
  await click(1);
  assert.equal(a.slots[0].item, planks);
  assert.equal(a.slots[0].count, 4);
  await click(0,0,1,stale);
  assert.equal(count(planks), 0, 'stale crafting result accepted');
  assert.equal(a.slots[1].count, 2, 'stale click consumed ingredients');
  await click(0,0,1);
  assert.equal(count(planks), 8);
  assert.equal(a.slots[0].count + a.slots[1].count, 0);
  // Place one plank per grid cell and return the remaining four to the bag.
  const source = find(planks);
  await click(source);
  for (const cell of [1,3,2,4]) {
    await click(cell,1);
    if (cell === 3) {
      assert.equal(a.slots[0].item, stick);
      assert.equal(a.slots[0].count, 4);
    }
  }
  await click(source);
  assert.equal(a.slots[0].item, table);
  await click(0,0,1);
  assert.equal(count(table), 1);
  assert.equal(count(planks), 4);
  assert.equal(count(stick), 0, 'preview created items');
  await click(find(planks));
  await click(2);
  a.socket.write(a.packet(19, vi(0)));
  await until(() => count(planks) === 4 && !a.slots[2].count, 'return grid on close');
  assert.equal(count(table), 1);
  assert.equal(a.cursor.count, 0);
  console.log('PASS: grid preview, shift crafting, table recipe and grid return');
}

try {
  const a = await join('CoreAlpha', false, observe);
  const b = await join('CoreBravo', false, observe);
  await until(() => b.peers.has(a.id) && a.peers.has(b.id), 'mutual spawn');
  if (phase === 'write') {
    assert(!a.blocks.includes(1), 'test world already populated');
    process.send('give CoreAlpha stone 1');
    await until(() => a.slots[36]?.item === 1, 'placement stack');
    a.socket.write(a.packet(66, vi(0), position(9,63,7), vi(1), floats(0.5,1,0.5),
      Buffer.alloc(2), vi(1)));
    await until(() => a.acks.has(1) && b.blocks.at(-1) === 1 && !a.slots[36].count, 'saved placement');
    process.send('save');
    await crafting(a);
  } else {
    await until(() => [a,b].every(c => c.blocks.at(-1) === 1), 'both players see restored stone');
    process.send('give CoreAlpha diamond_pickaxe 1');
    await until(() => a.slots[36]?.item === 1075, 'pickaxe');
    const action = (op, seq) => a.socket.write(a.packet(41, vi(op), stone, vi(1), vi(seq)));
    action(0,1);
    await until(() => a.acks.has(1), 'start mining restored block');
    await delay(500);
    action(3,2);
    await until(() => a.acks.has(2) && b.blocks.at(-1) === 0 &&
      a.slots.some(s => s?.item === 74 && s.count === 1), 'server collision state and restored block drop');
    console.log('PASS: server restart, persisted terrain, two viewers and mining after restore');
  }
} finally {
  for (const c of clients) c.socket.destroy();
}
