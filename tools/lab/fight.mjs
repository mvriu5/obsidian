// One tick per 50 ms during a Practice round. No timers or sockets here.
import {vi, floats} from './codec.mjs';

const FLOOR = 65, DOHYO = 71;
const DEG = 180 / Math.PI;
const healing = s => s?.potion === 25;
const stew = s => s?.item === 1084;
// Dohyo's top cells satisfy x² + z² <= 52. Check the footprint rather
// than the centre point so a partial overlap still supports the player.
function floorAt(x,z,sumo) {
  if (sumo) {
    for (const a of [Math.floor(x-.29999),Math.floor(x+.29999)])
      for (const b of [Math.floor(z-.29999),Math.floor(z+.29999)])
        if (a*a+b*b<=52) return DOHYO;
  }
  return FLOOR;
}

function nearest(client, pos, names) {
  const wanted = names ? new Set([names].flat().map(n => n.toLowerCase())) : null;
  let best, distance = Infinity;
  for (const p of client.peers.values()) {
    if (p.id === client.id || !p.name || (wanted && !wanted.has(p.name.toLowerCase()))) continue;
    const d = Math.hypot(p.x-pos[0],p.y-pos[1],p.z-pos[2]);
    if (d < distance) { best = p; distance = d; }
  }
  return best;
}

// interval: ticks between clicks. delay: ticks behind the target's last known
// position. error: aim deviation in degrees. Without a skill the fighter keeps
// perfect aim, which the packet fixtures rely on.
const levels = {
  beginner:{interval:6,delay:4,error:9,range:2.6,heal:7},
  average:{interval:3,delay:2,error:4,range:2.85,heal:11},
  expert:{interval:2,delay:1,error:1.2,range:2.95,heal:13}
};
const steady = {interval:4,delay:0,error:0,range:2.95,heal:13};
// Styles: rush holds W, strafe circles the target, reset releases W after each
// hit, defensive blockhits and backs off when low. See rules.mjs for the lists.

// A game client only sends an attack while its crosshair is on the target.
// Otherwise the click is a swing in the air.
function onTarget(eye,yaw,pitch,p) {
  const a = yaw/DEG, b = pitch/DEG;
  const ray = [-Math.sin(a)*Math.cos(b),-Math.sin(b),Math.cos(a)*Math.cos(b)];
  let near = 0, far = 3;
  for (const [i,min,max] of [[0,p.x-.3,p.x+.3],[1,p.y,p.y+1.8],[2,p.z-.3,p.z+.3]]) {
    if (Math.abs(ray[i]) < 1e-9) {
      if (eye[i] < min || eye[i] > max) return false;
      continue;
    }
    const t = [(min-eye[i])/ray[i],(max-eye[i])/ray[i]];
    near = Math.max(near,Math.min(...t));
    far = Math.min(far,Math.max(...t));
  }
  return near <= far;
}

// Small seeded generator, so a benchmark repeats the same decisions.
export function randomFrom(seed) {
  let a = seed>>>0;
  return () => {
    a = (a+0x6d2b79f5)|0;
    let t = Math.imul(a^(a>>>15),1|a);
    t = (t+Math.imul(t^(t>>>7),61|t))^t;
    return ((t^(t>>>14))>>>0)/4294967296;
  };
}

export function createFighter(client,{skill,style='rush',random=Math.random}={}) {
  const level = levels[skill] ?? steady;
  let pos, velocity, selected, running, time, nextAttack, nextHeal, nextSpeed, nextPearl;
  let side, nextSide, release, guard, retreat, nextRetreat, drift, trail, tracked;
  let actionUntil, nextSwap, sequence = 0;
  let goal, bedAttempts, nextBed, nextFire, bowRelease;
  const additions = new Set();
  function reset() {
    pos = client.pos?.slice();
    velocity = [0,0,0];
    selected = null;
    running = 0;
    side = random()<.5 ? 1 : -1;
    nextSide = release = guard = retreat = nextRetreat = 0;
    drift = [0,0];
    trail = [];
    tracked = null;
    time = nextAttack = nextHeal = nextSpeed = actionUntil = nextSwap = 0;
    nextPearl = 10;
    goal = null;
    bedAttempts = nextBed = nextFire = bowRelease = 0;
    additions.clear();
  }
  reset();

  function event(e) {
    if (e.type === 'teleport') {
      pos = e.pos.slice();
      velocity = [0,0,0];
      running = 0;
      guard = 0;
      trail = [];
      bowRelease = 0;
      actionUntil = 0;
      selected = null;
    } else if (e.type === 'velocity') {
      velocity = e.velocity.slice();
    } else if (e.type === 'block' && e.pos[1] >= FLOOR && e.pos[1] < FLOOR+2) {
      const key = e.pos.join(',');
      if (!e.state && e.pos[0]===goal && e.pos[1]===FLOOR && e.pos[2]===0) bedAttempts=3;
      if (e.state) additions.add(key);
      else additions.delete(key);
    }
  }

  function select(index) {
    if (index >= 0 && selected !== index) {
      client.send(54,Buffer.from([0,index]));
      selected = index;
    }
  }
  function use(index,yaw,pitch,duration) {
    select(index);
    client.send(67,vi(0),vi(++sequence),floats(yaw,pitch));
    actionUntil = time + duration;
  }

  function items(yaw, distance, kit) {
    const bar = client.slots.slice(36,45);
    const potion = bar.findIndex(healing);
    const soup = bar.findIndex(stew);
    const apple = bar.findIndex(s => s?.item === 1123);
    const speed = bar.findIndex(s => s?.potion === 13);
    const pearl = bar.findIndex(s => s?.item === 1289);
    const fire = bar.findIndex(s => s?.item === 1394);
    if (bowRelease) {
      if (time >= bowRelease) {
        client.send(41,vi(6),Buffer.alloc(8),vi(1),vi(++sequence));
        bowRelease = 0;
      }
      return true;
    }
    if (client.hp <= level.heal && time >= nextHeal) {
      if (soup >= 0) {
        use(soup,yaw,0,1);
        nextHeal = time+5;
        return true;
      }
      if (potion >= 0) {
        use(potion,yaw,90,5);
        nextHeal = time+16;
        return true;
      }
      if (apple >= 0) {
        // Keep the hand steady through the 1600 ms eating window.
        use(apple,yaw,0,35);
        nextHeal = time+85;
        return true;
      }
    }
    if (speed >= 0 && time >= nextSpeed && distance > 5) {
      use(speed,yaw,90,6);
      nextSpeed = time+1200;
      return true;
    }
    if (kit === 'archer') {
      const bow = bar.findIndex(s => s?.item === 1031);
      if (bow >= 0 && client.slots.some(s=>s.item===1032 && s.count>0)) {
        select(bow);
        client.send(67,vi(0),vi(++sequence),floats(yaw,0));
        bowRelease = time+21;
        return true;
      }
    }
    if (fire >= 0 && time >= nextFire && distance > 5) {
      use(fire,yaw,Math.atan2(.75,distance)*DEG,3);
      nextFire=time+22;
      return true;
    }
    if (pearl >= 0 && time >= nextPearl && distance > 10 && client.hp > 10) {
      // Approximate a ground impact a couple of blocks short of the target.
      const range = distance-2;
      const pitch = Math.atan2(1.5 - 0.015*(range/1.5)**2,range)*DEG;
      use(pearl,yaw,pitch,4);
      nextPearl = time+65;
      return true;
    }
    select(bar.findIndex(s => [1058,1068,1073,1083].includes(s?.item)));
    if (time >= nextSwap && Number.isInteger(client.state)) {
      // Number-key swap moves an empty bowl back into the inventory.
      const empty = bar.findIndex(s => s?.count === 0 || s?.item === 1029);
      const reserve = client.slots.findIndex((s,i) => i >= 9 && i < 36 &&
        ((potion < 0 && healing(s)) || stew(s)));
      if (empty >= 0 && reserve >= 0) {
        client.send(18,vi(0),vi(client.state),Buffer.from([0,reserve,empty,2,0,0]));
        nextSwap = time+10;
      }
    }
    return false;
  }

  function mineBed() {
    // The marker is one cell at x = ±16. Wait for a block update before
    // retrying and return to duelling even if the acknowledgement was lost.
    const cell = Buffer.alloc(8);
    cell.writeBigInt64BE((BigInt(goal)<<38n)|65n);
    client.send(46);
    client.send(41,vi(0),cell,vi(1),vi(++sequence));
    bedAttempts++;
    nextBed=time+12;
  }

  // Delayed observation plus slowly wandering error, like a mouse correction.
  function observe(p) {
    if (tracked !== p.id) { trail = []; tracked = p.id; }
    trail.push([p.x,p.y,p.z]);
    if (trail.length > level.delay+1) trail.shift();
    if (level.error) drift = drift.map(v => v*.8+(random()+random()-1)*level.error*.9);
    const [x,y,z] = trail[0];
    return {id:p.id,x,y,z};
  }
  function block(yaw,pitch) {
    if (![1058,1068,1073].includes(client.slots[36+(selected??0)]?.item)) return;
    client.send(67,vi(0),vi(++sequence),floats(yaw,pitch));
    guard = time+3;
  }
  function unblock() {
    client.send(41,vi(6),Buffer.alloc(8),vi(1),vi(++sequence));
    guard = 0;
  }

  function clear(x,z) {
    for (const dx of [-0.3,0.3]) for (const dz of [-0.3,0.3]) {
      const cell = [Math.floor(x+dx),FLOOR,Math.floor(z+dz)];
      if (additions.has(cell.join(','))) return false;
      cell[1]++;
      if (additions.has(cell.join(','))) return false;
    }
    return true;
  }

  function tick(mode,targetName,kit) {
    if (client.closed || client.hp <= 0 || !pos) return;
    time++;
    const active = mode === 'fight' || mode === 'approach';
    const seen = active && nearest(client,pos,targetName);
    const p = seen && observe(seen);
    if (guard && time >= guard) unblock();
    const [x,y,z] = pos;
    const beds = kit==='bedfight' || kit==='fireballfight';
    const advance = mode==='fight' && (kit==='bridge' || (beds && bedAttempts<3));
    if(advance && goal===null) goal=x<.5?16:-16;
    const marker = advance && beds && Math.hypot(goal+.5-x,.5-z)<3.1;
    // Each side takes its own lane on the opening rush.
    const lane=advance ? Math.sign(goal)*Math.min(1.7,Math.abs(goal+.5-x)/3) : 0;
    const dx = advance ? goal+.5-x : p ? p.x-x : 0;
    const dz = advance ? .5+lane-z : p ? p.z-z : 0;
    const gap = Math.hypot(dx,dz);
    const dohyo = kit === 'sumo' || kit === 'stickfight' || (!kit && y >= DOHYO);
    const grounded = y === floorAt(x,z,dohyo);
    if (!advance && !p && !running && grounded && !velocity.some(Boolean)) return;
    const stop = advance ? (beds ? 2 : .3) : kit==='archer' && client.slots.some(s=>s.item===1032) ? 13 : 2.2;
    const free = time >= actionUntil && !guard;
    const duel = mode==='fight' && p && !advance && gap < 5;
    if (style==='defensive' && duel && client.hp <= 8 && time >= nextRetreat) {
      retreat = time+15;
      nextRetreat = time+80;
    }
    const back = duel && free && time < retreat;
    const walk = !back && gap > stop && free && time >= release;
    // Stay on the small Dohyo instead of circling over its rim.
    const circle = style==='strafe' && duel && free && !dohyo && gap > .5;
    if (circle && time >= nextSide) {
      side = random()<.5 ? 1 : -1;
      nextSide = time+12+Math.floor(random()*18);
    }
    const keys = (walk ? 65 : back ? 2 : 0) | (circle ? side > 0 ? 8 : 4 : 0);
    if (keys !== running) {
      client.send(43,vi(keys));
      running = keys;
    }
    let speed = walk ? Math.min(gap-stop,0.28) / gap : back ? -.13/gap : 0;
    let mx = dx*speed, mz = dz*speed;
    if (circle) {
      mx -= dz/gap*side*.18;
      mz += dx/gap*side*.18;
      const length = Math.hypot(mx,mz);
      if (length > .28) { mx *= .28/length; mz *= .28/length; }
    }
    speed = gap ? Math.hypot(mx,mz)/gap : 0;
    const acceleration = grounded ? 0.454 : 0.09;
    const [vx,vy,vz] = velocity;
    let nx = x + vx + mx*acceleration, nz = z + vz + mz*acceleration;
    if (!clear(nx,nz)) {
      // Slide around player-placed blocks in BuildUHC.
      if (clear(nx,z) && Math.abs(nx-x)>0.01) nz = z;
      else if (clear(x,nz) && Math.abs(nz-z)>0.01) nx = x;
      else {
        nx = x-dz*speed*0.5;
        nz = z+dx*speed*0.5;
        if (!clear(nx,nz)) { nx = x; nz = z; }
      }
    }
    const floor = floorAt(nx,nz,dohyo);
    const ny = Math.max(floor,y+vy);
    const drag = grounded ? 0.546 : 0.91;
    const carry = value => Math.abs(value*drag)<0.003 ? 0 : value*drag;
    velocity = [carry(nx-x),ny === floor ? 0 : (vy-0.08)*0.98,carry(nz-z)];
    pos = [nx,ny,nz];
    const aim = marker ? {x:goal+.5,y:64.35,z:.5} : p;
    const distance = aim ? Math.hypot(aim.x-nx,aim.z-nz) : 0;
    const yaw = aim ? Math.atan2(nx-aim.x,aim.z-nz)*DEG + (marker ? 0 : drift[0]) : 0;
    const drop = kit==='archer' ? .025*(distance/3)**2 : 0;
    const pitch = aim ? Math.max(-90,Math.min(90,
      Math.atan2(ny+1.62-aim.y-1.15-drop,distance)*DEG + (marker ? 0 : drift[1]*.5))) : 0;
    const coords = Buffer.alloc(24);
    pos.forEach((value,i) => coords.writeDoubleBE(value,i*8));
    client.send(31,coords,floats(yaw,pitch),vi(ny === floor ? 1 : 0));
    if (mode !== 'fight' || time < actionUntil) return;
    if (marker) {
      if(time>=nextBed)mineBed();
      return;
    }
    if (!p) return;
    if (kit!=='sumo' && items(yaw,distance,kit)) return;
    if (guard) return;
    if (Math.hypot(distance,ny-p.y) <= level.range && time >= nextAttack) {
      client.send(46);
      nextAttack = time+level.interval;
      if (!onTarget([nx,ny+1.62,nz],yaw,pitch,seen)) return;
      client.send(1,vi(p.id));
      if (style==='reset') release = time+2;
      if (style==='defensive' && random()<.35) block(yaw,pitch);
    }
  }
  return {tick,event,reset};
}
