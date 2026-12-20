// node tools/v03.mjs [port] [compression threshold or off]
// Run on a fresh offline loopback instance with operators = ["CoreAlpha"].
import assert from 'node:assert/strict';
import { setTimeout as delay } from 'node:timers/promises';
import { clients, join, until } from './core.mjs';

function observe(client) {
  const messages = [];
  const hurt = [], poses=[];
  client.onPacket = (id, data) => {
    if(id===102 && data.length===8 && data[4]===6){assert.equal(data[5],20,'Pose serializer'); poses.push(data[6]);}
    if (id === 125) {
      assert.equal(data[0], 8, 'Expected anonymous NBT string');
      const end = 3 + data.readUInt16BE(1);
      assert.equal(data.length, end + 1, 'Expected one overlay flag');
      const text = data.toString('utf8', 3, end).replace(/^§d§l◆ §8┃ /,'').replaceAll(' §8┃ §f',' | ').replace(/§[0-9a-fklmnor]/gi,'');
      messages.push(text);
      console.log(text);
    } else if (id === 44) {
      let entity = 0;
      for (let i = 0; i < 5; i++) {
        entity |= (data[i] & 127) << (7 * i);
        if (data[i] < 128) {
          assert.equal(data.length, i + 5, 'Expected hurt yaw');
          hurt.push(entity);
          return;
        }
      }
      assert.fail('Malformed hurt animation');
    }
  };
  async function command(args, expected) {
    const text = Buffer.from('obsidian ' + args);
    assert(text.length < 128);
    const start = messages.length;
    client.socket.write(client.packet(7, Buffer.from([text.length]), text));
    await until(() => messages.slice(start).some(line => expected.test(line)),
      '/obsidian ' + args + ' response ' + expected);
  }
  return { command, hurt, poses };
}

try {
  const admin = await join('CoreAlpha');
  const { command, hurt, poses } = observe(admin);
  await command('stats', /tps|mspt/i);
  await command('ping', /\d+\s*ms/i);
  await command('combat profile legacy', /legacy/i);
  await command('combat knockback horizontal 0.4', /0\.4/);
  await command('combat knockback vertical 0.35', /0\.35/);
  await command('combat', /vertical 0\.35/);
  await command('combat reach 3', /\b3\b/);
  await command('combat debug', /debug/i);
  await command('hitbox debug', /hitbox/i);
  for(const removed of ['bot spawn','kit','give arrow','enchant sharpness 1']) await command(removed,/Use .obsidian help/);
  assert(!admin.sword && admin.peers.size===0);
  const peer=await join('CoreBravo');
  await until(()=>poses.includes(0),'standing pose');
  await observe(peer).command('combat reach 5',/permission/i);
  peer.socket.write(peer.packet(43,Buffer.from([32])));
  await until(()=>poses.includes(5),'crouching pose');
  peer.socket.write(peer.packet(43,Buffer.from([0])));
  await until(()=>poses.at(-1)===0,'standing again');
  const attack=admin.hit(peer); admin.socket.write(Buffer.concat([attack,attack]));
  await until(()=>hurt.includes(peer.id),'unarmed hit'); await delay(550);assert.deepEqual(hurt,[peer.id]);
  admin.socket.write(admin.packet(42,Buffer.from([admin.id,1,0])));
  const initial=admin.teleports;
  for(const [i,y] of [0.42,0.753,1.001,1.166,1.249,1.252,1.177,1.024,0.797,0.496,0.122,0].entries()){
    if(i===3) admin.socket.write(admin.packet(43,Buffer.from([32])));
    const pos=Buffer.alloc(25);pos.writeDoubleBE(8+0.33*(i+1));pos.writeDoubleBE(64+y,8);pos.writeDoubleBE(6.75,16);pos[24]=Number(y===0);
    admin.socket.write(admin.packet(30,pos));await delay(i===4?325:50);
  }
  assert.equal(admin.teleports,initial,'unexpected sprint jump correction');
  await command('reload', /reloaded/i);
  await command('combat', /vertical 0\.4,/);
  peer.left = true; peer.socket.destroy(); await until(() => !admin.peers.has(peer.id), 'peer despawn');
  console.log('PASS: commands, player poses, melee, immunity and sprint jump');
} finally {
  for (const client of clients) client.socket.destroy();
}
