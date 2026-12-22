'use strict';
// Reconstruct a Practice match from observed positions. Nothing here sends gameplay packets.
const FightCamera=(()=>{
  let gl,program,terrain,movers,staticSize,frame=0,model,roster=[],id='',tracking='';
  let spin=0,tilt=.32,radius=1,center,previous=0,heading=0,dist=0;
  let live=false,points=new Map();
  let analysing=false,lastTime,firstPerson=false;
  // Free flight. Null while the camera orbits or follows somebody.
  let fly=null,speed=9,view={pos:[0,12,-20],yaw:0,pitch:.5};
  const pressed=new Set(),trail=new Map();
  function analysisControl(){
    if($('analysis'))return;
    const toggle=document.createElement('button');
    toggle.type='button';toggle.id='analysis';toggle.textContent='Analyse';
    toggle.title='Hitboxen, Geschwindigkeit, Impuls und Distanz anzeigen';
    toggle.setAttribute('aria-pressed','false');
    toggle.onclick=()=>{
      analysing=!analysing;
      toggle.setAttribute('aria-pressed',String(analysing));
      toggle.textContent=analysing?'✓ Analyse':'Analyse';
    };
    $('camBar').append(toggle);
  }
  const sin=Math.sin,cos=Math.cos,pi=Math.PI;
  const delta=a=>Math.atan2(sin(a),cos(a));
  const mix=(a,b,k)=>a+(b-a)*k;
  const hex=s=>[0,2,4].map(i=>parseInt(s.slice(i,i+2),16)/255);
  const palette=geometry.palette.map(hex);
  const faceIndices=[[4,5,7,6],[1,0,2,3],[5,1,3,7],[0,4,6,2],[6,7,3,2],[0,1,5,4]];
  const shades=[.72,.87,.7,.84,1.04,.46];
  function quad(out,points,color,shade){
    for(const i of [0,1,2,0,2,3]){
      const [x,y,z]=points[i];
      out.push(x,y,z,color[0]*shade,color[1]*shade,color[2]*shade);
    }
  }
  function cube(out,fn,color,mask=63,light=1){
    const pts=Array.from({length:8},(_,i)=>fn(i&1,(i>>1)&1,(i>>2)&1));
    for(let i=0;i<6;i++) if(mask&(1<<i))quad(out,faceIndices[i].map(j=>pts[j]),color,light*shades[i]);
  }
  let scene,base,kitName,masked='',patches,patchSize=0,lastTiles;
  const cellKey=(x,y,z)=>x*65536+y*256+z;
  const ground=index=>index===0?92:index===7?71:65;
  const itemName=v=>String(v||'').replace(/^minecraft:/,'').toLowerCase();
  function colorFor(name){
    if(name.includes('diamond'))return '58f0ee';
    if(name.includes('gold'))return 'ffcd68';
    if(name.includes('iron'))return 'dadeea';
    if(name.includes('leather'))return '9e6852';
    if(name.includes('netherite'))return '65556c';
    if(name.includes('plank')||name.includes('wood'))return 'd19a5e';
    if(name.includes('wool'))return name.includes('pink')?'eb76a7':'eee6e8';
    if(name.includes('water'))return '4189e0';
    if(name.includes('lava')||name.includes('fire'))return 'ff681c';
    if(name.includes('pearl'))return '2fdec0';
    if(name.includes('potion'))return 'fa3b86';
    return '8c899a';
  }
  function baseMap(index,kit){
    const bytes=atob(index===0?geometry.lobby:geometry.arenas[index-1]),cells=new Map();
    for(let i=0;i<bytes.length;i+=4){
      const x=bytes.charCodeAt(i)-128,y=bytes.charCodeAt(i+1)-128,z=bytes.charCodeAt(i+2)-128;
      cells.set(x*65536+y*256+z,{x,y,z,c:palette[bytes.charCodeAt(i+3)]});
    }
    // Highlands uses three distinct objective layouts in addition to the base map.
    if(index===4&&['bridge','bedfight','fireballfight'].includes(kit)){
      const put=(x,y,z,color)=>cells.set(cellKey(x,y,z),{x,y,z,c:hex(color)});
      const bridge=kit==='bridge';
      if(bridge){
        for(const [key,{x,z}] of cells){
          const a=Math.abs(x),b=Math.abs(z);
          if(a<28&&b<21&&a+b<41&&!(a>=9&&a<=21&&b<=5))cells.delete(key);
        }
        for(let x=-8;x<=8;x++)for(let z=-1;z<=1;z++)put(x,-1,z,!x?'c6fcff':!z?'d19a5e':'644539');
      }
      for(const sign of [-1,1]){
        const tone=sign<0?'248b93':'bf716c';
        for(let i=-2;i<=2;i++)for(let z=-2;z<=2;z++){
          const edge=Math.max(Math.abs(i),Math.abs(z));
          put(sign*(16+i),-1,z,edge===2?tone:edge&&!bridge?'f9efe3':'f8ca4d');
        }
        for(const z of [-3,3])for(let y=0;y<6;y++)put(sign*18,y,z,!y||y===4?'3c3548':y===3?'ffecad':tone);
        for(let z=-4;z<=4;z++){put(sign*18,5,z,tone);put(sign*18,6,z,sign<0?'53bbce':'eb76a7');}
        if(!bridge)put(sign*16,0,0,'eb76a7');
      }
    }
    return cells;
  }
  function build(cells,removed){
    const offset=[1,-1,65536,-65536,256,-256];
    // Reserve exactly the visible faces. Avoid a multi-million-element JS array for the lobby.
    let faces=0;
    const masks=new Uint8Array(cells.size);
    let at=0;
    for(const key of cells.keys()){
      if(removed.has(key)){at++;continue;}
      let visible=0;
      for(let j=0;j<5;j++)if(!cells.has(key+offset[j])||removed.has(key+offset[j])) {visible|=1<<j;faces++;}
      masks[at++]=visible;
    }
    const data=new Float32Array(faces*36);
    let cursor=0;
    const vertices={push(x,y,z,r,g,b){
      data[cursor++]=x;data[cursor++]=y;data[cursor++]=z;
      data[cursor++]=r;data[cursor++]=g;data[cursor++]=b;
    }};
    at=0;
    for(const {x,y,z,c} of cells.values()){
      const visible=masks[at++];
      if(!visible)continue;
      const brightness=.97+Math.sin(17*x+37*z+4*y)*.044;
      cube(vertices,(a,b,d)=>[x+a,y+b,z+d],c,visible,brightness);
    }
    return data;
  }
  function updateMap(index,kit,tiles){
    const rebuild=model!==index||kit!==kitName;
    if(!rebuild&&tiles===lastTiles)return;
    if(rebuild){base=baseMap(index,kit);model=index;kitName=kit;}
    lastTiles=tiles;
    const removed=new Set(),variants=new Map(),vertices=[];
    for(const [x,height,z,state,label] of tiles||[]){
      const y=height-ground(index);
      if(Math.max(Math.abs(x),Math.abs(z),Math.abs(y))>=120)continue;
      const key=cellKey(x,y,z);
      if(base.has(key))removed.add(key);
      if(!state)continue;
      const water=state>=89&&state<=104,lava=state>=105&&state<=120;
      const level=water?state-89:lava?state-105:0;
      const color=hex(water?'4b96ee':lava?'ff711c':colorFor(itemName(label)));
      variants.set(key,{x,y,z,color,fluid:water||lava,level});
    }
    const signature=[...removed].join(',');
    if(rebuild||signature!==masked){
      masked=signature;
      const mesh=build(base,removed);
      gl.bindBuffer(gl.ARRAY_BUFFER,terrain);
      gl.bufferData(gl.ARRAY_BUFFER,mesh,gl.STATIC_DRAW);
      staticSize=mesh.length/6;
      if(index===0)base.clear(); // The static lobby never receives replay patches.
    }
    const offset=[1,-1,65536,-65536,256,-256];
    for(const [key,{x,y,z,color,fluid,level}] of variants){
      let visible=0;
      const height=fluid&&!variants.has(key+256)?level>=8?1:(8-level)/9:1;
      for(let j=0;j<6;j++){
        const other=key+offset[j];
        if((!variants.has(other)&&(!base.has(other)||removed.has(other)))||(j<4&&fluid))visible|=1<<j;
      }
      if(visible)cube(vertices,(a,b,c)=>[x+a,y+height*b,z+c],color,visible,.96+sin(x*15+z*13)*.045);
    }
    gl.bindBuffer(gl.ARRAY_BUFFER,patches);
    gl.bufferData(gl.ARRAY_BUFFER,new Float32Array(vertices),gl.DYNAMIC_DRAW);
    patchSize=vertices.length/6;
  }
  const vert=`
    attribute vec3 pos;
    attribute vec3 color;
    uniform vec3 eye, rightDir, upDir, forward;
    uniform vec2 focal;
    varying vec3 tint;
    varying float depth, height;
    void main() {
      vec3 rel=pos-eye;
      depth=dot(rel,forward);
      height=pos.y;
      gl_Position=vec4(dot(rel,rightDir)*focal.x,dot(rel,upDir)*focal.y,depth*1.0004-.16,depth);
      tint=color;
    }`;
  const frag=`
    precision mediump float;
    varying vec3 tint;
    varying float depth, height;
    uniform float clipNear;
    void main(){
      if(height>.01 && depth<clipNear) discard;
      float haze=smoothstep(12.,57.,depth)*.63;
      gl_FragColor=vec4(mix(tint,vec3(.48,.37,.70),haze),1.);
    }`;
  function init(canvas){
    gl=canvas.getContext('webgl',{alpha:true,antialias:true});
    if(!gl)return false;
    program=gl.createProgram();
    for(const [kind,src] of [[gl.VERTEX_SHADER,vert],[gl.FRAGMENT_SHADER,frag]]){
      const shader=gl.createShader(kind);gl.shaderSource(shader,src);gl.compileShader(shader);
      if(!gl.getShaderParameter(shader,gl.COMPILE_STATUS))throw Error(gl.getShaderInfoLog(shader));
      gl.attachShader(program,shader);
    }
    gl.linkProgram(program);
    if(!gl.getProgramParameter(program,gl.LINK_STATUS))throw Error(gl.getProgramInfoLog(program));
    gl.useProgram(program);gl.enable(gl.DEPTH_TEST);gl.clearColor(0,0,0,0);
    patches=gl.createBuffer();terrain=gl.createBuffer();movers=gl.createBuffer();
    return true;
  }
  function draw(buffer,count,clip){
    gl.bindBuffer(gl.ARRAY_BUFFER,buffer);
    for(const [key,offset] of [['pos',0],['color',12]]){
      const loc=gl.getAttribLocation(program,key);
      gl.enableVertexAttribArray(loc);
      gl.vertexAttribPointer(loc,3,gl.FLOAT,false,24,offset);
    }
    gl.uniform1f(gl.getUniformLocation(program,'clipNear'),clip);
    gl.drawArrays(gl.TRIANGLES,0,count);
  }
  const fabrics=['6444bc','1495bd','cc394b','e78a32','358464','6b53cc','b14eab','876432'].map(hex);
  // Live samples arrive every 100 ms. Glide between them.
  function flight(id){
    const t=trail.get(id);
    if(!t)return null;
    const k=Math.min(1,(performance.now()-t.at)/110);
    return t.to.map((v,j)=>mix(t.from[j],v,k));
  }
  function track(state){
    const next=new Map(),at=performance.now();
    if(state?.live)for(const [id,,...pos] of state.shots){
      const to=pos.slice(0,3);
      next.set(id,{from:flight(id)||to,to,at});
    }
    trail.clear();
    for(const [id,t] of next)trail.set(id,t);
  }
  function steer(dt){
    const on=k=>pressed.has(k)?1:0,step=speed*dt;
    const ahead=on('forward')-on('back'),side=on('right')-on('left');
    const scale=step/Math.max(1,Math.hypot(ahead,side));
    const s=sin(fly.yaw),c=cos(fly.yaw);
    shift([(-s*ahead-c*side)*scale,(on('up')-on('down'))*step,(c*ahead-s*side)*scale]);
  }
  function shift(by){
    const limit=[[-110,110],[-40,90],[-110,110]];
    fly.pos=fly.pos.map((v,j)=>Math.min(limit[j][1],Math.max(limit[j][0],v+by[j])));
  }
  function effects(out){
    const floor=ground(model);
    const box=(x,y,z,size,color)=>cube(out,(a,b,c)=>[x+(a-.5)*size,y+(b-.5)*size,z+(c-.5)*size],hex(color));
    for(const shot of scene.shots.slice(0,512)){
      const [id,name,,,,owner,yaw,pitch]=shot,[x,worldY,z]=flight(id)||shot.slice(2,5);
      const item=itemName(name),y=worldY-floor;
      if(item.includes('rod')||item.includes('hook')){
        box(x,y,z,.146,'ee575c');box(x,y+.11,z,.11,'fff7db');
        const origin=roster.find(p=>p.source===owner)?.pos;
        if(origin){
          const dx=origin[0]-x,dy=origin[1]-floor+1.17-y,dz=origin[2]-z;
          const sag=Math.min(.55,Math.hypot(dx,dz)*.055);
          for(let i=0;i<12;i++){
            const cord=(u,d)=>[x+dx*u+d,y+dy*u-sag*sin(pi*u),z+dz*u];
            const a=i/12,b=a+1/12;
            quad(out,[cord(a,-.009),cord(a,.009),cord(b,.009),cord(b,-.009)],hex('252335'),1);
            quad(out,[cord(a,0),cord(b,0),cord(b,0).map((v,j)=>j===1?v+.015:v),cord(a,0).map((v,j)=>j===1?v+.015:v)],hex('252335'),1);
          }
        }
      }else if(item==='bow'||item.includes('arrow')){
        const u=(Number(yaw)||0)*pi/180,v=(Number(pitch)||0)*pi/180;
        for(let i=-6;i<=2;i++){
          const d=i*.071;
          box(x+sin(u)*cos(v)*d,y+sin(v)*d,z+cos(u)*cos(v)*d,i===2?.114:.072,i===2?'dedcff':i<-4?'ddd0c2':'a0673b');
        }
      }else{
        const flame=item.includes('fire');
        box(x,y,z,flame?.42:.213,flame?'f77333':item.includes('snow')||item==='egg'?'fbfaf1':colorFor(item));
        if(flame)box(x,y+.18,z,.22,'ffda66');
        if(item.includes('potion'))box(x,y+.13,z,.096,'edcbff');
      }
    }
    const tones={14:'fa5466',69:'9b939e',56:'ff8dca',70:'bc71ff',80:'8cd4ff',72:'958eaa',81:'80d851',25:'ffd76b',11:'efefff',13:'ffdcba'};
    for(const {age,data:[x,y,z,kind]} of scene.particles){
      for(let j=0;j<8;j++){
        const a=j*2.4+x+z,d=.07+age*.048;
        box(x+d*sin(a),y-floor+sin(j*3.1)*.25+age*.05,z+d*cos(a),.09-age*.005,tones[kind]||'ffecd3');
      }
    }
  }
  function figure(out,q,p,time){
    const [x,y,z]=q.xyz,rot=q.rot,C=cos(rot),S=sin(rot);
    const hurt=scene&&!scene.live?p.hurtAt>0&&time-p.hurtAt<230:q.damage>time;
    const armor=slot=>p.gear?.[5]?.slots?.find(e=>e.slot===slot)?.stack?.item;
    const tint=hurt?hex('fa666d'):armor(6)?hex(colorFor(itemName(armor(6)))):fabrics[q.shirt];
    const project=(a,b,d)=>[x+C*a-S*d,y+b,z+S*a+C*d];
    const box=(cx,cy,cz,w,h,d,color,angle=0,pivot=cy)=>{
      const s=sin(angle),c=cos(angle);
      cube(out,(i,j,k)=>{
        const u=(j-.5)*h+cy-pivot,v=cz+(k-.5)*d;
        return project(cx+(i-.5)*w,pivot+u*c+v*s,v*c-u*s);
      },color);
    };
    const dark=hex('282341'),pants=hex(armor(7)?colorFor(itemName(armor(7))):'403759'),white=hex('f3f5ff');
    const age=p.actionAt==null?-1:time-p.actionAt;
    const swing=age<0?0:Math.max(0,1-age/300);
    const walk=sin(q.step)*q.pace*.65;
    const armAngle=p.flags?.[3]?1.58:p.flags?.[2]?1.2:.25+Math.sin(swing*pi)*1.12;
    const skin=q.skin,hair=q.hair;
    box(0,.965,0,.54,.66,.31,tint);
    box(0,1.21,0,.56,.11,.34,white);
    box(0,.73,0,.55,.09,.33,dark);
    box(0,.73,.18,.13,.09,.045,hex('ffce66'));
    for(const side of [-1,1]){
      const a=side*walk;
      box(side*.136,.37,0,.24,.55,.26,pants,a,.66);
      box(side*.136,.1,.02,.25,.19,.32,armor(8)?hex(colorFor(itemName(armor(8)))):dark,a,.66);
      const b=side===1?armAngle:-a;
      box(side*.395,1.035,0,.23,.39,.29,tint,b,1.21);
      box(side*.395,.746,0,.21,.23,.25,skin,b,1.21);
      box(side*.395,.85,0,.235,.085,.275,dark,b,1.21);
    }
    const hy=1.21-.48*cos(armAngle),hz=.48*sin(armAngle);
    const blade=(v,w,h,d,col)=>cube(out,(i,j,k)=>{
      const a=armAngle+.31,l=v+(j-.5)*h,b=(k-.5)*d;
      return project(.395+(i-.5)*w,hy+l*cos(a)-b*sin(a),hz+l*sin(a)+b*cos(a));
    },col);
    const held=itemName(p.gear?.[1]),off=itemName(p.gear?.[2]);
    if(off&&off!=='air')box(-.4,.7,.23,.186,.19,.19,hex(colorFor(off)));
    if(held==='fishing_rod'||held==='stick'||(!p.gear&&p.kit==='stickfight')){
      blade(.25,.075,.75,.075,hex('ac7554'));
    }else if(held==='bow'||(!p.gear&&p.kit==='archer')){
      for(let j=-3;j<=3;j++)blade(j*.15,.075,.17,.08,hex('d99955'));
    }else if(p.gear&&!held.includes('sword')){
      if(held&&held!=='air')blade(.12,.25,.3,.25,hex(colorFor(held)));
    }else if(p.kit!=='sumo'&&model!==7){
      blade(.11,.34,.075,.115,hex('e8b249'));
      const metal=p.gear?hex(colorFor(held)):['classic','bridge'].includes(p.kit)?white:
        ['bedfight','fireballfight'].includes(p.kit)?hex('918d96'):hex('58f0ee');
      blade(.49,.12,.7,.09,metal);
      blade(.87,.07,.07,.07,white);
    }
    box(0,1.55,0,.565,.55,.565,skin);
    box(0,1.77,0,.59,.19,.59,hair);
    if(armor(5))box(0,1.78,0,.64,.235,.63,hex(colorFor(itemName(armor(5)))));
    if(p.burning)for(let j=0;j<6;j++){
      const phase=j*1.03+time*.003
      box(.36*sin(phase),.38,.34*cos(phase),.24,.6+.22*sin(phase*4),.15,hex(j%2?'f2681a':'ffbb34'))
    }
    for(const [,effect] of p.effects||[]){
      const phase=time*.004+Number(effect);
      for(let j=0;j<4;j++)box(.48*sin(phase+j*2),.2+(phase*.2+j*.39)%1.55,.48*cos(phase+j*2),.05,.05,.05,hex('bf9bff'));
    }
    box(0,1.56,-.19,.58,.35,.2,hair);
    for(const side of [-1,1]){
      box(side*.26,1.63,.19,.065,.19,.21,hair);
      box(side*.138,1.54,.285,.13,.074,.018,white);
      box(side*.108,1.54,.3,.064,.074,.018,dark);
    }
    box(0,1.395,.29,.12,.034,.02,hex('873f51'));
    // Small ground marker, separate from the model while airborne.
    cube(out,(a,b,d)=>[x+(a-.5)*.81,.008+b*.013,z+(d-.5)*.81],tint,16,.74);
  }
  // Distances are reconstructed from the visible snapshot. This is not a
  // server-side raycast: no lag compensation or obstacle checks are inferred.
  function drawAnalysis(g,fighters,time,w,h,project){
    g.save();
    const source=Math.max(0,roster.findIndex(p=>p.name===tracking));
    const chosen=roster[source],origin=fighters[source].xyz.slice();
    origin[1]+=chosen.eyeHeight??1.62;
    const fresh=(t,age)=>Number.isFinite(t)&&time>=t&&time-t<age;
    const magnitude=v=>Array.isArray(v)&&v.length===3&&v.every(Number.isFinite)?Math.hypot(...v):null;
    const format=v=>Number.isFinite(v)?v.toFixed(2).replace('.',','):'–';
    function segment(a,b,col,arrow=false){
      const start=project(a),end=project(b);
      if(!start||!end)return;
      g.beginPath();g.moveTo(...start);g.lineTo(...end);
      if(arrow){
        const angle=Math.atan2(end[1]-start[1],end[0]-start[0]);
        for(const offset of [-.48,.48]){
          g.moveTo(...end);
          g.lineTo(end[0]-7*cos(angle+offset),end[1]-7*sin(angle+offset));
        }
      }
      g.strokeStyle=col;g.lineWidth=arrow?2.5:1.25;g.stroke();
    }
    let distance=Infinity,destination,opponent,priority=false;
    fighters.forEach(({xyz},i)=>{
      const p=roster[i], [width,height]=p.hitbox||[.6,1.8];
      const size=[width,height,width],lo=xyz.map((v,j)=>v-(j===1?0:width/2));
      const corners=Array.from({length:8},(_,n)=>lo.map((v,j)=>v+((n>>j)&1)*size[j]));
      const col=i===source?'#ffdc86':p.team&&p.team===chosen.team?'#92beff':'#fa98b5';
      for(let n=0;n<8;n++)for(const bit of [1,2,4]){
        if(!(n&bit))segment(corners[n],corners[n|bit],col);
      }
      const mid=[xyz[0],xyz[1]+.88,xyz[2]];
      for(const [vec,color] of [[p.velocity,'#67f6ec'],[fresh(p.impulseAt,650)?p.impulse:null,'#ffa455']]){
        if(magnitude(vec)>.01)segment(mid,mid.map((v,j)=>v+vec[j]*3),color,true);
      }
      if(i===source||(chosen.team&&p.team===chosen.team))return;
      const end=origin.map((v,j)=>Math.max(lo[j],Math.min(v,lo[j]+size[j])));
      const d=Math.hypot(...end.map((v,j)=>v-origin[j]));
      const attacked=p.name===chosen.attackTarget&&fresh(chosen.attackAt,850);
      if(attacked||(!priority&&d<distance)){
        destination=end;distance=d;opponent=p;priority=attacked;
      }
    });
    if(destination){
      g.setLineDash([5,4]);segment(origin,destination,'#fff4c0');g.setLineDash([]);
    }
    // Draw the standard 3-block aim reference only when angles were observed.
    if(Number.isFinite(chosen.yaw)&&Number.isFinite(chosen.pitch)){
      const u=chosen.yaw*pi/180,v=chosen.pitch*pi/180;
      const dir=[-sin(u)*cos(v),-sin(v),cos(u)*cos(v)];
      segment(origin,origin.map((n,j)=>n+3*dir[j]),'#d5acff');
    }
    const short=p=>p?.name.replace(/^Lab[0-9]{8}_/,'Lab ')||'–';
    const lines=[
      ['#ffdc86',short(chosen)+' → '+short(opponent)],
      ['#fff4c0','Auge → Box   '+format(distance)+' m'],
      ['#d5acff','Reach beim Schlag   '+format(priority?chosen.reach:null)+' m'],
      ['#67f6ec','Tempo   '+format(magnitude(chosen.velocity))+' m/Tick'],
      ['#ffa455','Impuls  '+format(fresh(chosen.impulseAt,650)?magnitude(chosen.impulse):null)+' m/Tick']
    ];
    const compact=w<540,box=compact?164:212,x=w-box-10,y=10;
    g.fillStyle='#100e20ed';g.fillRect(x,y,box,94);
    g.font='bold '+(compact?10:12)+'px Consolas, monospace';g.textAlign='left';
    lines.forEach(([col,text],i)=>{g.fillStyle=col;g.fillText(text,x+9,y+16+i*17,box-18);});
    g.restore();
  }
  function frameStep(now){
    if(!live)return;
    frame=requestAnimationFrame(frameStep);
    if(now-previous<(model===0?(roster.length?40:65):25)||(!roster.length&&model!==0)||document.hidden)return;
    const dt=Math.min(.12,(now-previous)/1000);
    previous=now;
    const time=replayClock()??Date.now(),w=surface.clientWidth,h=surface.clientHeight;
    const replay=replayClock()!=null;
    if(replay&&(time<lastTime||time-lastTime>500)){points.clear();center=null;}
    lastTime=time;
    if(!w||!h)return;
    const ratio=Math.min(1.75,devicePixelRatio||1);
    for(const canvas of [surface,gl.canvas]){
      if(canvas.width!==Math.round(w*ratio)||canvas.height!==Math.round(h*ratio)){
        canvas.width=Math.round(w*ratio);canvas.height=Math.round(h*ratio);
      }
    }
    const fighters=roster.map((p,i)=>{
      const goal=[p.pos[0],p.pos[1]-ground(model),p.pos[2]];
      if(!points.has(p.name)){
        const ctx=portrait(p.name).getContext('2d');
        const sample=(x,y)=>Array.from(ctx.getImageData(x,y,1,1).data.slice(0,3),v=>v/255);
        points.set(p.name,{xyz:goal,rot:0,shirt:p.team||(i%7)+1,pace:0,step:0,hair:sample(28,21),skin:sample(28,42)});
      }
      const q=points.get(p.name),prev=q.xyz;
      q.xyz=analysing||replay?goal:goal.map((v,j)=>Math.abs(v-prev[j])>5?v:mix(prev[j],v,1-Math.exp(-dt*13)));
      const step=Math.hypot(q.xyz[0]-prev[0],q.xyz[2]-prev[2]);
      q.step+=step*2.9;
      q.pace=mix(q.pace,Math.min(1,step/(dt*2.8)),.24);
      if(q.hp!=null&&p.hp<q.hp)q.damage=time+230;
      q.hp=p.hp;
      const rival=roster.find(a=>a!==p&&(!p.team||a.team!==p.team));
      const yaw=Number.isFinite(p.yaw)?p.yaw*pi/180:rival?Math.atan2(p.pos[0]-rival.pos[0],rival.pos[2]-p.pos[2]):0;
      q.rot+=delta(yaw-q.rot)*(analysing||replay?1:1-Math.exp(-dt*18));
      return q;
    });
    const lead=points.get(tracking);
    const focus=lead&&fighters.includes(lead)?[lead]:fighters;
    const target=[0,1.08,0];
    for(const q of focus)q.xyz.forEach((v,j)=>target[j]+=v/focus.length);
    const spread=Math.max(0,...focus.map(q=>Math.hypot(q.xyz[0]-target[0],q.xyz[2]-target[2])));
    const pov=firstPerson&&lead&&fighters.includes(lead)?roster[fighters.indexOf(lead)]:null;
    const aspect=w/h, f=pov?1.43/radius:2.04;
    const desired=Math.max(lead?4.7:model===0?(focus.length?25:85):5.7,spread*(1.15+f/aspect)+2.45)*radius;
    const k=1-Math.exp(-dt*7);
    if(!center){center=target;dist=desired;heading=lead?lead.rot:0;}
    center=center.map((v,i)=>mix(v,target[i],k));
    dist=mix(dist,desired,k);
    heading+=delta((lead?lead.rot:0)-heading)*k;
    if(fly)steer(dt);
    const yaw=fly?fly.yaw:pov?lead.rot:heading+spin;
    const pitch=fly?fly.pitch:pov?Math.max(-90,Math.min(90,pov.pitch??0))*pi/180:tilt;
    const cs=cos(yaw),sn=sin(yaw),ct=cos(pitch),st=sin(pitch);
    const forward=[-sn*ct,-st,cs*ct],up=[-sn*st,ct,cs*st];
    // At yaw zero the view faces south, with west on the right.
    const right=[-cs,0,-sn];
    const eye=fly?fly.pos:pov?[lead.xyz[0],lead.xyz[1]+(pov.eyeHeight??(pov.sneak?1.27:1.62)),lead.xyz[2]]:center.map((v,j)=>v-dist*forward[j]);
    if(!fly)view={pos:eye,yaw,pitch};
    gl.viewport(0,0,gl.canvas.width,gl.canvas.height);
    gl.clear(gl.COLOR_BUFFER_BIT|gl.DEPTH_BUFFER_BIT);
    for(const [name,v] of [['eye',eye],['rightDir',right],['upDir',up],['forward',forward]]) gl.uniform3fv(gl.getUniformLocation(program,name),v);
    gl.uniform2f(gl.getUniformLocation(program,'focal'),f/aspect,f);
    draw(terrain,staticSize,pov||fly?0:dist*.88);
    if(patchSize)draw(patches,patchSize,0);
    const vertices=[];
    if(scene)effects(vertices);
    if(roster[0]?.kit==='bridge')for(const side of [-1,1]){
      cube(vertices,(a,b,c)=>[16*side-1+a*3,.004+b*.004,-1+c*3],
        hex(side===1?'f66e91':'55d4ed'),16);
    }
    const blocks=roster.find(p=>p.blocks)?.blocks||[];
    for(const [x,y,z,block] of blocks){
      const fluid=block>=89;
      const col=hex(block===14?'807d92':block===15?'cf9055':block<105?'499cfa':'ff6118');
      cube(vertices,(a,b,c)=>[x+a,y+b*(fluid?.82:1),z+c],col);
    }
    fighters.forEach((q,i)=>{if(roster[i]!==pov)figure(vertices,q,roster[i],time);});
    gl.bindBuffer(gl.ARRAY_BUFFER,movers);
    gl.bufferData(gl.ARRAY_BUFFER,new Float32Array(vertices),gl.DYNAMIC_DRAW);
    draw(movers,vertices.length/6,0);
    const g=surface.getContext('2d');
    g.setTransform(ratio,0,0,ratio,0,0);g.clearRect(0,0,w,h);
    if(pov){
      g.fillStyle='#fff';g.fillRect(w/2-7,h/2-1,14,2);g.fillRect(w/2-1,h/2-7,2,14);
    }
    if(analysing&&fighters.length)drawAnalysis(g,fighters,time,w,h,xyz=>{
      const dot=dir=>dir.reduce((v,n,j)=>v+n*(xyz[j]-eye[j]),0);
      const depth=dot(forward);
      if(depth<.15)return null;
      const scale=h*.5*f/depth;
      return [w/2+scale*dot(right),h/2-scale*dot(up)];
    });
    g.font='bold 12px Consolas, monospace';g.textAlign='center';
    hits=[];
    fighters.forEach((q,i)=>{
      if(roster[i]===pov)return;
      const p=roster[i],dot=v=>v.reduce((sum,n,j)=>sum+n*(q.xyz[j]+(j===1?2.08:0)-eye[j]),0);
      if(dot(forward)<.15)return;
      const scale=h*.5*f/dot(forward);
      const u=w/2+scale*dot(right);
      let v=h/2-scale*dot(up);
      const tag=p.name.replace(/^Lab[0-9]{8}_/,'Lab ')+(p.hp==null?'':'  '+Math.ceil(p.hp)+' ♥');
      const width=g.measureText(tag).width+18;
      for(const hit of hits)if(Math.abs(hit.u-u)<width&&Math.abs(hit.v-v)<27)v=hit.v-28;
      g.fillStyle='#100e20e6';g.fillRect(u-width/2,v-20,width,24);
      g.fillStyle=p.name===tracking?'#ffdd84':'white';g.fillText(tag,u,v-4);
      if(p.hp!=null){
        g.fillStyle=p.hp<7?'#ff5e76':'#61efbd';g.fillRect(u-width/2,v+2,width*Math.max(0,p.hp)/20,3);
      }
      hits.push({u,v:v-7,name:p.name,size:32});
    });
  }
  function stop(){
    if(!live)return;
    live=false;cancelAnimationFrame(frame);center=null;points.clear();
    const g=surface.getContext('2d');g.resetTransform();g.clearRect(0,0,surface.width,surface.height);
    hits=[];
  }
  function start(map,key,rows,state){
    if(!gl&&!init($('stage')))return false;
    analysisControl();
    if(state!==scene)track(state);
    scene=state;updateMap(map,rows[0]?.kit,state?.tiles);
    roster=rows.filter(p=>p.pos&&(map===0||p.status!=='Zuschauer'));
    for(const name of points.keys())if(!roster.some(p=>p.name===name))points.delete(name);
    if(!roster.length&&map!==0)return false;
    if(!live||key!==id){points.clear();center=null;tracking='';firstPerson=false;fly=null;pressed.clear();spin=0;tilt=map===0?.73:.32;radius=1;id=key;}
    const select=$('tracking'),keys=roster.map(p=>p.name);
    if(!keys.includes(tracking)){tracking='';firstPerson=false;}
    if(select.dataset.list!==keys.join(',')){
      select.dataset.list=keys.join(',');
      select.replaceChildren(new Option('Alle im Bild',''),new Option('Freie Kamera','fly:'),...keys.map(n=>new Option('Ego · '+n,'pov:'+n)),...keys.map(n=>new Option('Folge '+n,n)));
    }
    select.value=mode();
    if(!live){live=true;frame=requestAnimationFrame(frameStep);}
    return true;
  }
  const mode=()=>fly?'fly:':(firstPerson?'pov:':'')+tracking;
  function turn(dx,dy){
    if(fly){fly.yaw+=dx*.005;fly.pitch=Math.min(1.55,Math.max(-1.55,fly.pitch+dy*.005));return;}
    if(firstPerson)return;
    spin+=dx*.009;tilt=Math.min(1.47,Math.max(.05,tilt+dy*.007));
  }
  function press(key,on){if(on)pressed.add(key);else pressed.delete(key);}
  // The wheel sets the flight speed. Elsewhere it zooms.
  function wheel(dy){
    if(fly)speed=Math.min(40,Math.max(2,speed*Math.exp(-dy*.0015)));
    else zoomBy(Math.exp(Math.max(-240,Math.min(240,dy))*.0012));
  }
  function follow(name){
    pressed.clear();
    if(name==='fly:'){
      fly??={...view,pos:view.pos.slice()};
      firstPerson=false;tracking='';$('tracking').value=name;
      return;
    }
    fly=null;firstPerson=name.startsWith('pov:');tracking=firstPerson?name.slice(4):name;spin=0;center=null;radius=1;$('tracking').value=name;
  }
  function zoomBy(n){
    if(fly){
      if(!n)fly={pos:[0,16,-24],yaw:0,pitch:.55};
      else{
        const d=(1-n)*12,c=cos(fly.pitch);
        shift([-sin(fly.yaw)*c*d,-sin(fly.pitch)*d,cos(fly.yaw)*c*d]);
      }
      return;
    }
    radius=n?Math.min(model===0?5:2.4,Math.max(model===0?.09:.42,radius*n)):1;if(!n){spin=0;tilt=model===0?.73:.32;}
  }
  return {start,stop,turn,follow,zoomBy,press,wheel,mode,percent:()=>Math.round(100/radius)+'%',active:()=>live};
})();
