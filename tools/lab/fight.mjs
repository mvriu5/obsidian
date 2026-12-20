// One tick per 50 ms during a Practice round. No timers or sockets here.
import {vi, floats} from './codec.mjs';

const FLOOR = 65; // Common playing surface of the six Practice maps.
const DEG = 180 / Math.PI;
const healing = s => s?.potion === 25;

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

export function createFighter(client) {
  let pos, velocity, selected, running, time, nextAttack, nextHeal, nextSpeed, nextPearl;
  let actionUntil, nextSwap, sequence = 0;
  const additions = new Set();
  function reset() {
    pos = client.pos?.slice();
    velocity = [0,0,0];
    selected = null;
    running = false;
    time = nextAttack = nextHeal = nextSpeed = actionUntil = nextSwap = 0;
    nextPearl = 10;
    additions.clear();
  }
  reset();

  function event(e) {
    if (e.type === 'teleport') {
      pos = e.pos.slice();
      velocity = [0,0,0];
      running = false;
      selected = null;
    } else if (e.type === 'velocity') {
      velocity = e.velocity.slice();
    } else if (e.type === 'block' && e.pos[1] >= FLOOR && e.pos[1] < FLOOR+2) {
      const key = e.pos.join(',');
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

  function items(yaw, distance) {
    const bar = client.slots.slice(36,45);
    const potion = bar.findIndex(healing);
    const apple = bar.findIndex(s => s?.item === 1123);
    const speed = bar.findIndex(s => s?.potion === 13);
    const pearl = bar.findIndex(s => s?.item === 1289);
    if (client.hp <= 13 && time >= nextHeal) {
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
    if (pearl >= 0 && time >= nextPearl && distance > 10 && client.hp > 10) {
      // Approximate a ground impact a couple of blocks short of the target.
      const range = distance-2;
      const pitch = Math.atan2(1.5 - 0.015*(range/1.5)**2,range)*DEG;
      use(pearl,yaw,pitch,4);
      nextPearl = time+65;
      return true;
    }
    select(bar.findIndex(s => s?.item === 1068 || s?.item === 1073));
    if (potion < 0 && time >= nextSwap && Number.isInteger(client.state)) {
      const empty = bar.findIndex(s => s?.count === 0);
      const reserve = client.slots.findIndex((s,i) => i >= 9 && i < 36 && healing(s));
      if (empty >= 0 && reserve >= 0) {
        client.send(18,vi(0),vi(client.state),Buffer.from([0,reserve,empty,2,0,0]));
        nextSwap = time+10;
      }
    }
    return false;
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

  function tick(mode,targetName) {
    if (client.closed || client.hp <= 0 || !pos) return;
    time++;
    const active = mode === 'fight' || mode === 'approach';
    const p = active && nearest(client,pos,targetName);
    const [x,y,z] = pos;
    const dx = p ? p.x-x : 0, dz = p ? p.z-z : 0;
    const gap = Math.hypot(dx,dz);
    const grounded = y <= FLOOR;
    if (!p && !running && grounded && !velocity.some(Boolean)) return;
    const walk = gap > 2.2 && time >= actionUntil;
    if (walk !== running) {
      client.send(43,vi(walk ? 65 : 0));
      running = walk;
    }
    const speed = walk ? Math.min(gap-2.2,0.28) / gap : 0;
    const acceleration = grounded ? 0.454 : 0.09;
    const [vx,vy,vz] = velocity;
    let nx = x + vx + dx*speed*acceleration, nz = z + vz + dz*speed*acceleration;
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
    const ny = Math.max(FLOOR,y+vy);
    const drag = grounded ? 0.546 : 0.91;
    const carry = value => Math.abs(value*drag)<0.003 ? 0 : value*drag;
    velocity = [carry(nx-x),ny === FLOOR ? 0 : (vy-0.08)*0.98,carry(nz-z)];
    pos = [nx,ny,nz];
    const distance = p ? Math.hypot(p.x-nx,p.z-nz) : 0;
    const yaw = p ? Math.atan2(nx-p.x,p.z-nz)*DEG : 0;
    const pitch = p ? Math.atan2(ny+1.62-p.y-1.15,distance)*DEG : 0;
    const coords = Buffer.alloc(24);
    pos.forEach((value,i) => coords.writeDoubleBE(value,i*8));
    client.send(31,coords,floats(yaw,pitch),vi(ny === FLOOR ? 1 : 0));
    if (!p || mode !== 'fight' || time < actionUntil) return;
    if (items(yaw,distance)) return;
    if (Math.hypot(distance,ny-p.y) <= 2.95 && time >= nextAttack) {
      client.send(46);
      client.send(1,vi(p.id));
      nextAttack = time+4;
    }
  }
  return {tick,event,reset};
}
