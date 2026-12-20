// node tools/duel.mjs [port] [expected threshold or off] — optional duel plugin enabled.
import assert from 'node:assert/strict';
import { setTimeout as delay } from 'node:timers/promises';
import { join, clients, until } from './core.mjs';
try {
  const a = await join('ObsidianOne', true);
  const b = await join('ObsidianTwo', true);
  assert.notEqual(a.id, b.id);
  await delay(100);
  b.hp.length = b.impulses = 0;
  const hit = a.hit(b);
  a.socket.write(Buffer.concat([hit, hit]));
  await until(() => b.hp.includes(12) && b.impulses > 0, 'first sword hit and knockback');
  await delay(600);
  assert.equal(b.hp.at(-1), 12, 'Second hit bypassed damage immunity');
  assert.equal(b.impulses, 1, 'Second hit repeated knockback');
  a.socket.write(hit);
  await until(() => b.hp.at(-1) === 4 && b.impulses >= 2, 'hit after immunity expired');
  await delay(600);
  a.socket.write(hit);
  await until(() => b.hp.at(-1) === 20 && a.hp.at(-1) === 20, 'KO and round reset');
  await delay(100);
  a.socket.write(hit);
  await until(() => b.hp.at(-1) === 12, 'first hit in next round');
  console.log('PASS: two Java 779 sessions, 49 chunks each, 20 → 12 → 12 → 4 HP, KO, reset, next hit');
} finally {
  for (const c of clients) c.socket.destroy();
}

