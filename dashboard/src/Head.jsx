import React from 'react'
export const Head=React.memo(function Head({name='',size=32}){
 let h=2166136261
 for(const s of name) h=Math.imul(h^s.charCodeAt(0),16777619)>>>0
 const hair=['#382842','#b95531','#ffca53','#4167af','#d8ccff','#7043cc','#304664','#f47d99','#34a68e','#703d28'][(h>>>3)%10]
 const skin=['#fcbe8f','#cf8658','#a85a40','#f7a878','#ffdbb6'][(h>>>12)%5]
 const eye=['#4975cd','#27314e','#158673','#4a238d'][h%4]
 return <svg width={size} height={size} viewBox="0 0 10 11" aria-hidden="true" style={{flexShrink:0}}>
  <path fill={hair} d="M0 1L2 0L10 2V10L8 11L0 9Z"/>
  <path fill="#ffffff38" d="M0 1L2 0L10 2L8 3Z"/>
  <path fill="#10091e55" d="M8 3L10 2V10L8 11Z"/>
  <g transform="matrix(1 .25 0 1 0 1)">
   <rect y="2" width="8" height="6" fill={skin}/>
   {Array.from({length:8},(_,i)=><rect key={i} x={i} y="1" width="1" height={i===0||i===7?3:1+(h>>i&1)} fill={hair}/>)}
   <path fill="white" d="M1 4h2v1H1zM5 4h2v1H5z"/><path fill={eye} d="M2 4h1v1H2zM5 4h1v1H5z"/>
   <path fill="#56203785" d="M3 6h2v1H3z"/>{!!(h&512)&&<path fill={eye} d="M0 2h8v1H0z"/>}
  </g></svg>
})
