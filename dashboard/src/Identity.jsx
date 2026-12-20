import React from 'react'

export function Mark(){
 return <svg width="37" height="41" viewBox="0 0 38 42" aria-hidden="true">
  <path fill="#eee7ff" d="M19 0 37 10 19 20 1 10Z"/>
  <path fill="#bc9cff" d="M1 13 17.5 22.5V42L1 32Z"/>
  <path fill="#8653f8" d="M37 13 20.5 22.5V42L37 32Z"/>
  <path fill="#110f17" d="m19 6 7 4-7 4-7-4zM7 22l5 3v6l-5-3zM31 22l-5 3v6l5-3z"/>
 </svg>
}

function ridge(seed,base,scale){
 return Array.from({length:61},(_,i)=>{
 const h=base+scale*(Math.sin(seed+i*.15)+Math.sin(seed*2+i*.33)*.35+Math.sin(i*7.9+seed)*.22)
 return 'V'+Math.round(h/3)*3+'h4'
 }).join('')
}

export function Skyline(){
 return <svg className="sky" viewBox="0 0 240 142" aria-hidden="true" shapeRendering="crispEdges">
  <defs>
   <linearGradient id="dusk" x2="0" y2="1"><stop stopColor="#121216"/><stop offset="1" stopColor="#6847a2"/></linearGradient>
   <path id="pine" d="M0 0h3v6h3v6h3v3H6v3h6v5H3v6H0v-6h-9v-5h6v-3h-3v-3h3V6h3Z"/>
  </defs>
  <rect width="240" height="142" fill="url(#dusk)"/>
  {Array.from({length:31},(_,i)=><rect key={i} x={i*73%237} y={5+i*53%72} width={i%4?1:2} height={i%4?1:2} fill="#dfceff" opacity=".65"/>)}
  <path fill="#e1ccff" d="M154 31h18v3h6v6h3v18h-3v6h-6v3h-18v-3h-6v-6h-3V40h3v-6h6Z"/>
  {['#7055a1','#493572','#291f42','#121216'].map((fill,i)=><path key={fill} fill={fill} d={'M0 142'+ridge(i*2+3,75+i*16,17-i)+'V142Z'}/>)}
  {[2,19,33,60,92,190,213,225].map((x,i)=><use key={x} href="#pine" fill="#121216" transform={'translate('+x+' '+(94+i*23%22)+') scale('+(1+i%3*.24)+')'}/>)}
  <rect y="136" width="240" height="6" fill="#121216"/>
 </svg>
}
