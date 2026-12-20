// Launched by check.mjs. Test items come from the isolated server console.
import assert from 'node:assert/strict';
import { setTimeout as delay } from 'node:timers/promises';
import { pathToFileURL } from 'node:url';
import { clients, join, until } from './core.mjs';

export function vi(n) {
  const b = [];
  do { b.push((n & 127) | (n > 127 ? 128 : 0)); n >>>= 7; } while (n);
  return Buffer.from(b);
}
export function floats(...values) {
  const b = Buffer.alloc(values.length * 4);
  values.forEach((v, i) => b.writeFloatBE(v, 4*i));
  return b;
}
export function position(x,y,z) {
  const b = Buffer.alloc(8);
  b.writeBigUInt64BE((BigInt.asUintN(26,BigInt(x)) << 38n) | (BigInt.asUintN(26,BigInt(z)) << 12n) | BigInt.asUintN(12,BigInt(y)));
  return b;
}
export const stone = position(9,64,7);

export function observe(c) {
  c.slots = [];
  c.equipment = [];
  c.entities = [];
  c.blocks = [];
  c.effects = [];
  c.acks = new Set();
  c.menus = 0;
  c.onPacket = (id, b) => {
    let i = 0;
    function integer() {
      let n = 0;
      for (let shift = 0; shift <= 28; shift += 7) {
        const x = b.readUInt8(i++);
        n |= (x & 127) << shift;
        if (x < 128) return n;
      }
      throw Error('Bad VarInt');
    }
    function stack() {
      const count = integer();
      if (!count) return { count, item: 0 };
      const s = { count, item: integer(), enchants: {} };
      const components = integer();
      assert.equal(integer(), 0, 'unexpected removed components');
      for (let j = 0; j < components; ++j) {
        const type = integer();
        switch (type) {
          case 6: {assert.equal(integer(),8);const len=b.readUInt16BE(i);i+=2;s.name=b.toString("utf8",i,i+len);i+=len;break;}
          case 3: s.damage = integer(); break;
          case 13:
            for (let n = integer(); n > 0; --n) s.enchants[integer()] = integer();
            break;
          case 37:
            assert.equal(b.readFloatBE(i), 0);
            assert.equal(b.readFloatBE(i + 18), 0.5);
            i += 37;
            s.blocking = true;
            break;
          case 54:
            assert.equal(integer(), 1);
            s.potion = integer();
            assert.deepEqual(b.subarray(i, i+3), Buffer.alloc(3));
            i += 3;
            break;
          default: throw Error('Unexpected component ' + type);
        }
      }
      return s;
    }
    if (id === 1) {
      const entity = integer();
      i += 16;
      c.entities.push({ entity, type: integer() });
    } else if (id === 5) c.acks.add(integer());
    else if (id === 9 && b.subarray(0,8).equals(stone)) {
      i = 8;
      c.blocks.push(integer());
    } else if (id === 21 || id === 19) {
      if (integer() !== 0) return;
      c.state = integer();
      if (id === 21) {
        const slot = b.readInt16BE(i);
        i += 2;
        c.slots[slot] = stack();
      } else {
        c.menus++;
        assert.equal(integer(), 46);
        c.slots = Array.from({length: 46}, stack);
        c.cursor = stack();
      }
      assert.equal(i, b.length, 'inventory boundary');
    } else if (id === 105) {
      const entity = integer();
      const gear = c.equipment[entity] ??= [];
      let slot;
      do {
        slot = b.readUInt8(i++);
        gear[slot & 127] = stack();
      } while (slot & 128);
      assert.equal(i, b.length, 'equipment boundary');
    } else if (id === 136 && integer() === c.id) c.effects.push(integer());
  };
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) try {
  const a = await join('CoreAlpha');
  const b = await join('CoreBravo');
  observe(a);
  observe(b);
  await until(() => b.peers.has(a.id) && a.peers.has(b.id), 'mutual spawn');
  let seq = 0;
  const send = (...fields) => a.socket.write(a.packet(...fields));
  const give = item => process.send('give CoreAlpha '+item);
  const select = slot => send(54, Buffer.from([0, slot]));
  const action = (op, pos = Buffer.alloc(8)) => send(41, vi(op), pos, vi(1), vi(++seq));
  const use = (pitch = 85) => send(67, vi(0), vi(++seq), floats(0,pitch));
  const swap = async (menu, bar) => {
    const expected = a.slots[menu].item;
    send(18, vi(0), vi(a.state), Buffer.from([0, menu, bar, 2, 0, 0]));
    await until(() => a.slots[36+bar]?.item === expected, 'number-key swap ' + menu);
  };
  async function projectile(slot, type, charge = false) {
    const before = a.entities.length;
    select(slot);
    use();
    if (charge) {
      await delay(1100);
      action(6);
    }
    await until(() => a.entities.slice(before).some(e => e.type === type), 'projectile ' + type);
    await delay(350);
  }
  for (const item of ['diamond_sword','bow','fishing_rod','ender_pearl 16','healing','poison','speed','golden_apple 8','stone 64','arrow 64','diamond_pickaxe','bread 16','egg 16','snowball 16','shield','diamond_helmet','diamond_chestplate','diamond_leggings','diamond_boots']) give(item);
  await until(()=>a.slots[18]?.item===1110,'test items');
  for(let i=15;i<=18;i++){
    send(18,vi(0),vi(a.state),Buffer.from([0,i,0,1,0,0]));
    await until(()=>!a.slots[i].item,'shift equip armor');
  }
  await until(()=>b.equipment[a.id]?.[5]?.item===1107,'armor visible');
  assert.deepEqual(a.slots.slice(5,15).map(s => s.item),
    [1107,1108,1109,1110,1032,1075,1090,1172,1155,1471]);
  assert.deepEqual(a.slots.slice(36,45).map(s => s.item),
    [1073,1031,1210,1289,1467,1467,1467,1123,1]);
  assert.deepEqual(a.slots.slice(40,43).map(s => s.potion), [25,28,13]);
  assert(a.slots[36].blocking);
  give('arrow 3');
  await until(() => a.slots.some(s => s?.item === 1032 && s.count === 3), 'give arrow overflow');
  process.send('enchant CoreAlpha sharpness 2');
  await until(() => a.slots[36].enchants[33] === 2, 'sharpness II');
  a.socket.write(a.hit(b));
  await until(() => a.slots[36].damage === 1 && b.hp.at(-1) === 9.5, 'enchanted damage and wear');
  console.log('PASS armor, equipment, components and sword wear');

  select(8);
  send(66, vi(0), position(9,63,7), vi(1), floats(0.5,1,0.5), Buffer.alloc(2), vi(++seq));
  await until(() => a.acks.has(seq) && b.blocks.at(-1) === 1 && a.slots[44].count === 63, 'place stone');
  await swap(10,8);
  action(0, stone);
  action(3, stone);
  await until(() => a.acks.has(seq), 'early finish acknowledged');
  assert.equal(b.blocks.at(-1), 1, 'instant mining accepted');
  action(0, stone);
  action(2, stone);
  await until(() => a.acks.has(seq), 'mine cancellation acknowledged');
  await delay(500);
  action(3, stone);
  await until(() => a.acks.has(seq), 'cancelled finish acknowledged');
  assert.equal(b.blocks.at(-1), 1, 'cancelled mining accepted');
  assert(!a.slots[44].damage, 'invalid mining used durability');
  action(0, stone);
  await until(() => a.acks.has(seq), 'start mining');
  await delay(500);
  action(3, stone);
  await until(() => a.acks.has(seq) && b.blocks.at(-1) === 0 &&
    a.slots[44].damage === 1 && a.slots[10].count === 63 &&
    a.slots.some(s => s?.item === 74 && s.count === 1), 'timed mining, cobblestone drop and tool wear');
  await swap(14,8);
  action(8);
  await until(() => a.slots[45]?.item === 1471 && !a.slots[44].item, 'offhand shield');
  await swap(11,8);
  use();
  await until(() => a.acks.has(seq), 'bread use acknowledgment');
  await delay(1750);
  assert.equal(a.slots[44].count, 16, 'Bread consumed with full hunger');
  console.log('PASS place, break, inventory swap and shield');

  const inbound = a.onPacket;
  const arrows=[];
  a.onPacket=(id,body)=>{
    inbound(id,body);
    const n=a.slots[9]?.count;
    if(n!==arrows.at(-1))arrows.push(n);
  };
  await projectile(1,6,true);
  await until(()=>arrows.includes(63)&&arrows.at(-1)===64,'recover embedded arrow');
  assert.deepEqual(arrows.filter(n=>n!==64),[63]);
  assert.equal(a.slots.filter(s=>s?.item===1032).reduce((n,s)=>n+s.count,0),67,
    'one full arrow stack and the three overflow arrows');
  a.onPacket=inbound;
  assert.equal(a.slots[37].damage, 1);
  await projectile(2,162);
  use();
  await delay(300);
  await swap(12,8);
  await projectile(8,40);
  assert.equal(a.slots[44].count, 15);
  await swap(13,8);
  await projectile(8,125);
  assert.equal(a.slots[44].count, 15);
  action(5);
  await until(() => a.entities.some(e => e.type === 74), 'item drop');
  console.log('PASS bow, arrows, fishing rod, egg, snowball and drop');

  for (const slot of [4,5,6]) {
    await projectile(slot,110);
    assert.equal(a.slots[36+slot].count, 0);
  }
  await until(() => a.effects.includes(0) && a.effects.includes(18), 'speed and poison');
  select(7);
  use();
  await until(() => a.slots[43].count === 7 && a.effects.includes(9), 'golden apple and regeneration');
  const before = a.teleports;
  await projectile(3,45);
  await until(() => a.teleports > before && a.slots[39].count === 15, 'pearl teleport');
  console.log('PASS splash potions, food, effects and ender pearl');
} finally {
  for (const c of clients) c.socket.destroy();
}
