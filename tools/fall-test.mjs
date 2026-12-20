// Real movement and placement packets on a fresh flat world via check.mjs.
import assert from 'node:assert/strict';
import {setTimeout as delay} from 'node:timers/promises';
import {join, until, clients} from './core.mjs';

try {
  const c = await join('CoreAlpha');
  let ack = 0, seq = 0, placed = 0, inventory = false, responses = 0, hurt = 0;
  c.onPacket = (id, data) => {
    if (id === 19) inventory = true;
    if (id === 5) ack = data[0];
    if (id === 44) hurt++;
    if (id === 125) responses++;
    if (id === 9 && data.at(-1) === 1) placed++;
  };
  process.send('give CoreAlpha stone 20');
  await until(() => inventory, 'building material');
  const send = (...fields) => c.socket.write(c.packet(...fields));
  const move = async (x,y) => {
    const b = Buffer.alloc(25);
    b.writeDoubleBE(x); b.writeDoubleBE(y,8); b.writeDoubleBE(6.75,16);
    b[24] = Number(Number.isInteger(y));
    send(30,b);
    await delay(50);
  };
  async function pillar(x,y) {
    for (const dy of [0.42,0.753,1.001,1.166]) await move(x,y+dy);
    const b = Buffer.alloc(25);
    b.writeBigUInt64BE((BigInt(Math.floor(x))<<38n) | (6n<<12n) | BigInt(y-1),1);
    b[9] = 1;
    b.writeFloatBE(0.5,10); b.writeFloatBE(1,14); b.writeFloatBE(0.75,18);
    b[24] = ++seq;
    send(66,b);
    await until(()=>ack===seq,'placement acknowledgement');
    assert.equal(placed,seq,'stone placed under player');
    for (const dy of [1.249,1.252,1.177,1.024,1]) await move(x,y+dy);
  }
  let x=8.5;
  await move(8.25,64);
  await move(x,64);
  for (const [height,jump] of [[2,true],[3,false],[3,true],[4,true]]) {
    for(let i=0;i<height;i++) await pillar(x,64+i);
    let y=64+height;
    let dy=jump?0.42:-0.0784;
    if(!jump) for(let i=1;i<=4;i++) await move(x+i*0.25,y);
    let tick=0;
    while(y>64) {
      y=Math.max(64,y+dy);
      await move(x+(jump?Math.min(1,++tick*0.25):1),y);
      dy=(dy-0.08)*0.98;
    }
    const before = responses;
    send(7,Buffer.from([13]),Buffer.from('obsidian ping'));
    await until(()=>responses>before,'landing processed');
    assert.equal(c.teleports,1,'unexpected correction');
    assert.equal(hurt,Number(height>3),'hurt event count');
    assert.equal(c.hp.at(-1)??20,height>3?19:20,'health after landing');
    x++;
  }
  console.log('PASS: 2 and 3 block jumps, 3 block walk-off, 4 block jump costs 1 HP');
} finally {
  for (const c of clients) c.socket.destroy();
}
