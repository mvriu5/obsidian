'use strict';
const portraits=new Map();
function portrait(name){
  if(portraits.has(name)) return portraits.get(name);
  const c=document.createElement('canvas');
  c.width=80;c.height=88;
  const g=c.getContext('2d');
  let h=2166136261;
  for(const s of name) h=Math.imul(h^s.charCodeAt(0),16777619)>>>0;
  const hair=['#382842','#b95531','#ffca53','#4167af','#d8ccff','#7043cc','#304664','#f47d99','#34a68e','#703d28'][(h>>>3)%10];
  const skin=['#fcbe8f','#cf8658','#a85a40','#f7a878','#ffdbb6'][(h>>>12)%5];
  const eye=['#4975cd','#27314e','#158673','#4a238d'][h%4];
  function tile(x,y,w,b,col) {g.fillStyle=col;g.fillRect(x,y,w,b);}
  g.transform(8,2,0,8,0,8);
  tile(0,0,8,8,skin);tile(0,0,8,2,hair);
  for(let i=0;i<8;i++){
    tile(i,2,1,((h>>>i)&1)+((h>>>(i+6))&1)*.5,hair);
    if((h>>>i)&1) tile(i,1,1,1,'#ffffff1d');
  }
  tile(0,2,1,2,hair);tile(7,2,1,2,hair);
  tile(1,4,2,1,'white');tile(5,4,2,1,'white');
  tile(2,4,1,1,eye);tile(5,4,1,1,eye);
  tile(3,5,2,1,'#54223332');tile(3,6,2,1,'#53243280');
  if(h&4096) {tile(0,6,2,2,hair);tile(6,6,2,2,hair);tile(2,7,4,1,hair);}
  else {tile(1,5,1,1,'#fd506454');tile(6,5,1,1,'#fd506454');}
  if(h&512){tile(0,2,8,1,eye);tile(3,2,2,1,'#ffe05a');}
  tile(0,7,8,1,'#31153a1a');
  g.setTransform(8,2,16,-8,0,8);tile(0,0,8,1,hair);tile(0,0,8,1,'#ffffff36');
  g.setTransform(16,-8,0,8,64,16);tile(0,0,1,8,hair);tile(0,4,.5,4,skin);tile(0,0,1,8,'#0e092458');
  if(portraits.size>128) portraits.clear();
  portraits.set(name,c);
  return c;
}
function head(name){
  const c=portrait(name).cloneNode();
  c.getContext('2d').drawImage(portrait(name),0,0);
  c.className='avatar';c.setAttribute('aria-hidden','true');
  return c;
}
function sky(canvas,w,h){
  canvas.width=w;canvas.height=h;
  const g=canvas.getContext('2d');
  let seed=95;
  const rand=()=>((seed=Math.imul(seed,1664525)+1013904223>>>0)/4294967296);
  const grad=g.createLinearGradient(0,0,0,h);
  ['#11112d','#322365','#8754b5','#ec8db3','#4d3e92','#161931'].forEach((c,i)=>grad.addColorStop([0,.31,.52,.65,.76,1][i],c));
  g.fillStyle=grad;g.fillRect(0,0,w,h);
  for(let i=0;i<w/3;i++){
    const x=Math.floor(rand()*w),y=Math.floor(rand()*.57*h);
    g.fillStyle='rgba(232,222,255,'+(.2+rand()*.7)+')';
    g.fillRect(x,y,2,2);
    if(i%13===0){g.fillRect(x-2,y,6,1);g.fillRect(x,y-2,1,6);}
  }
  const m=Math.round(w*.83),t=Math.round(h*.23),r=Math.max(16,Math.floor(h*.062));
  const glow=g.createRadialGradient(m,t,0,m,t,r*3.6);
  glow.addColorStop(0,'#ffdedb94');glow.addColorStop(1,'#ffcdc100');
  g.fillStyle=glow;g.fillRect(m-4*r,t-4*r,8*r,8*r);
  g.fillStyle='#ffeaca';g.fillRect(m-r,t-r,r*2,r*2);
  g.fillStyle='#ffc69e';g.fillRect(m-r,t+r*.6,r*2,r*.4);
  for(let i=0;i<25;i++){
    const x=rand()*w,y=Math.round((.25+rand()*.36)*h/6)*6;
    g.fillStyle=i%3?'#ffc9e021':'#ffd5ba46';
    g.fillRect(x-55,y,40+rand()*120,6);g.fillRect(x-12,y-6,32,6);
  }
  for(let j=0;j<4;j++) {
    g.fillStyle=['#64448d','#463477','#2c2354','#181933'][j];
    let noise=0;
    for(let x=0;x<w;x+=9) {
      noise=noise*.8+rand()*13-6;
      const y=Math.round((h*(.69+j*.084-.19*Math.pow(Math.abs(x/w-.5)*2,3))+
        Math.sin(x*.027+j)*18+noise)/8)*8;
      g.fillRect(x,y,9,h);
      if(j>=2 && rand()<.14){
        g.fillRect(x,y-31,5,36);g.fillRect(x-8,y-22,21,10);g.fillRect(x-4,y-30,13,9);
      }
    }
  }
}
const textures=new Map();
function texture(file,ready){
  if(!textures.has(file)){
    const img=new Image();
    img.onload=ready;img.src=file;textures.set(file,img);
  }
  return textures.get(file);
}
function drawMap(canvas,model,top,players,zoom,pan,selected,ready,small=false){
  const w=canvas.clientWidth,h=canvas.clientHeight;
  if(!w||!h) return [];
  const dpr=Math.min(window.devicePixelRatio||1,2);
  if(canvas.width!==Math.round(w*dpr)||canvas.height!==Math.round(h*dpr)){
    canvas.width=w*dpr;canvas.height=h*dpr;
  }
  const g=canvas.getContext('2d');
  g.setTransform(dpr,0,0,dpr,0,0);
  g.clearRect(0,0,w,h);
  const spec=top?model.top:model.iso, img=texture(spec.file,ready);
  if(!img.naturalWidth) return [];
  const k=Math.min(w/spec.w,h/spec.h)*(small?.97:.92)*zoom;
  const left=(w-spec.w*k)/2+pan.x,up=(h-spec.h*k)/2+pan.y;
  g.drawImage(img,left,up,spec.w*k,spec.h*k);
  const hits=[];
  for(const p of players){
    if(!p.pos) continue;
    const [x,y,z]=p.pos;
    const px=left+(x*spec.a+z*spec.b-spec.L)*spec.scale*k;
    const floor=model===atlas[0]?92:model===atlas[7]?71:65;
    const py=up+(x*spec.c+z*spec.d+(y-floor)*spec.e-spec.T)*spec.scale*k;
    const size=small?15:p.name===selected?36:players.length>8?22:28;
    let u=Math.round(px),v=Math.round(py-size*.78);
    const color=p.name===selected?'#fff189':p.team===2?'#ff8b9b':p.team===1?'#67dfff':p.external?'#ffb25d':'#bfa3ff';
    // Spread heads at the shared spawn and retain the actual foot point.
    for(let j=1;j<=48 && hits.some(b=>Math.abs(u-b.u)<size+2&&Math.abs(v-b.v)<size+4);j++){
      u=Math.round(px+Math.cos(j*2.4)*Math.sqrt(j)*size*.78);
      v=Math.round(py-size*.78+Math.sin(j*2.4)*Math.sqrt(j)*size*.78);
    }
    g.strokeStyle=color;g.lineWidth=1.5;g.beginPath();g.moveTo(px,py);g.lineTo(u,v);g.stroke();
    g.fillStyle=color;g.fillRect(px-2,py-2,4,4);
    g.fillStyle='#110e24';g.fillRect(u-size/2-2,v-size/2-2,size+4,size+5);
    g.strokeRect(u-size/2-2,v-size/2-2,size+4,size+5);
    g.drawImage(portrait(p.name),u-size/2,v-size/2,size,size);
    if(p.hp!=null){g.fillStyle=p.hp<7?'#ff677f':'#57ecaf';g.fillRect(u-size/2,v+size/2+1,size*Math.max(0,p.hp)/20,2);}
    hits.push({u,v,name:p.name,size});
  }
  return hits;
}
