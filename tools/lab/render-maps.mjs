// Offline orthographic render. Input comes from export-layouts.rs.
import {readFileSync,writeFileSync} from 'node:fs';
import {deflateSync,crc32} from 'node:zlib';
const colors={
deepslate_tiles:'45435d',stone_bricks:'89849b',polished_blackstone_bricks:'362b4c',smooth_quartz:'fff7ee',dark_prismarine:'246373',grass_block:'8bcc5b',gold_block:'ffbb36',warped_planks:'279093',oxidized_copper:'45c5b2',moss_block:'679247',quartz_pillar:'ece0ff',cyan_stained_glass:'27d6ff',ochre_froglight:'fff68e',cherry_leaves:'ff92c4',pink_wool:'ff9bce',magenta_wool:'d0449a',amethyst_block:'ae7bf6',dark_oak_log:'553347',oak_fence:'994d32',calcite:'ede3ff',sea_lantern:'e0ffff',oak_leaves:'3cac70',flowering_azalea_leaves:'82bc69',light_blue_stained_glass:'6ce8ff',purple_stained_glass:'8833df',pearlescent_froglight:'ffedff',purpur_block:'bb82c6',polished_diorite:'e2ddee',copper_block:'ff8553',polished_andesite:'aeacc4',oak_wood:'935631',nether_bricks:'502947',glowstone:'fff092',cobblestone:'655a70',quartz_block:'fffdf5',lapis_block:'285ed1',sandstone:'ffcf81',polished_granite:'ce7256',end_stone_bricks:'fff0b0',oak_log:'894b29',snow_block:'effeff',blue_ice:'3682ed',packed_ice:'80ccff',glass:'b3f7ff',mossy_cobblestone:'71977b',andesite:'74687e',dirt:'a67550',stone:'8b8798',oak_planks:'d29a58',diamond_block:'31e7e2',white_wool:'ffffff',obsidian:'342450',netherite_block:'554557'};
const names=['Astral Court','Citadel','Oasis','Glacier','Highlands','Zenith','Ember','Dohyo','Sakura','Reef','Eclipse'];
const sets=names.map(()=>new Map()),key=(x,y,z)=>x*65536+y*256+z;
for(const line of readFileSync(process.argv[2],'utf8').trim().split(/\r?\n/)){
  const [i,a,b,c,m]=line.split(' '), x=+a,y=+b,z=+c;
  if(!sets[i] || ![x,y,z].every(Number.isInteger) || !Object.hasOwn(colors,m))
    throw Error('Invalid map cell: '+line);
  sets[i].set(key(x,y,z),{x,y,z,color:parseInt(colors[m],16)});
}
for(const [i,set] of sets.entries())if(!set.size)throw Error('Missing layout: '+names[i]);
function u(n){const b=Buffer.alloc(4);b.writeUInt32BE(n);return b}
function chunk(type,...parts){
  const b=Buffer.concat([Buffer.from(type),...parts]);
  return Buffer.concat([u(b.length-4),b,u(crc32(b))]);
}
const dir=f=>new URL('public/'+f,import.meta.url);
function render(data,index,flat){
  const voxels=[...data.values()].sort((a,b)=>(a.x-a.z+a.y)-(b.x-b.z+b.y));
  const [a,b,c,d,e]=flat?[1,0,0,1,0]:[.866,.5,.28,-.485,-.828];
  const project=(x,y,z)=>[x*a+z*b,x*c+z*d+y*e];
  let L=Infinity,R=-Infinity,T=Infinity,B=-Infinity;
  for(const {x,y,z} of voxels){
    const [u,v]=project(x,y,z);
    L=Math.min(L,u);R=Math.max(R,u);T=Math.min(T,v);B=Math.max(B,v);
  }
  L-=1;R+=2;T-=2;B+=2;
  const scale=Math.min(1520/(R-L),1020/(B-T)),w=Math.ceil((R-L)*scale),h=Math.ceil((B-T)*scale),stride=w*4+1;
  const buf=Buffer.alloc(h*stride);
  function face(points,color,light){
    const r=Math.min(255,(color>>16)*light),g=Math.min(255,(color>>8&255)*light),blue=Math.min(255,(color&255)*light);
    const pts=points.map(([x,y,z])=>{const [u,v]=project(x,y,z);return [(u-L)*scale,(v-T)*scale]});
    const ys=pts.map(p=>p[1]);
    for(let j=Math.ceil(Math.min(...ys)-.5);j<Math.max(...ys)-.5;j++){
      let m=w,n=0;
      for(let k=0;k<4;k++){
        const [x,y]=pts[k],[X,Y]=pts[(k+1)%4];
        if((y>j+.5)===(Y>j+.5)) continue;
        const u=x+(j+.5-y)*(X-x)/(Y-y);
        m=Math.min(m,u);n=Math.max(n,u);
      }
      for(let i=Math.ceil(m-.5);i<n-.5;i++){
        const at=j*stride+i*4+1;
        buf[at]=r;buf[at+1]=g;buf[at+2]=blue;buf[at+3]=255;
      }
    }
  }
  for(const {x,y,z,color} of voxels){
    const X=x+1,Y=y+1,Z=z+1;
    const grain=1+(((x*109+y*391+z*79)%17)/190);
    if(!flat&&!data.has(key(X,y,z)))face([[X,y,z],[X,Y,z],[X,Y,Z],[X,y,Z]],color,.58*grain);
    if(!flat&&!data.has(key(x,y,z-1)))face([[x,y,z],[X,y,z],[X,Y,z],[x,Y,z]],color,.78*grain);
    if(!data.has(key(x,Y,z))){
      const shadow=data.has(key(x-1,Y,z))||data.has(key(x,Y,z-1));
      face([[x,Y,z],[X,Y,z],[X,Y,Z],[x,Y,Z]],color,grain*(shadow?.81:1));
    }
  }
  const file='map-'+index+(flat?'-top':'')+'.png';
  writeFileSync(dir(file),Buffer.concat([Buffer.from('89504e470d0a1a0a','hex'),chunk('IHDR',u(w),u(h),Buffer.from([8,6,0,0,0])),chunk('IDAT',deflateSync(buf,{level:9})),chunk('IEND')]));
  return {file,w,h,scale,L,T,a,b,c,d,e};
}
const atlas=sets.map((data,i)=>({name:names[i],iso:render(data,i,false),top:render(data,i,true)}));
writeFileSync(dir('atlas.js'),'const atlas = '+JSON.stringify(atlas,null,2)+';\n');


const palette=Object.values(colors);
const arenas=sets.slice(1).map(data=>{
  const bytes=[];
  for(const {x,y,z,color} of data.values()){
    const shade=palette.findIndex(code=>parseInt(code,16)===color);
    if(shade<0 || [x,y,z].some(n=>n< -128||n>127)) throw Error('Unsupported map geometry');
    bytes.push(x+128,y+128,z+128,shade);
  }
  return Buffer.from(bytes).toString('base64');
});
writeFileSync(dir('geometry.js'),'const geometry = '+JSON.stringify({palette,arenas})+';\n');
