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
