import {build} from 'esbuild'
import {readFileSync,writeFileSync,mkdirSync,copyFileSync} from 'node:fs'
mkdirSync('dist',{recursive:true})
await build({entryPoints:['src/app.jsx'],external:['*.woff2','/camera.js'],bundle:true,minify:true,legalComments:'inline',outfile:'dist/app.js',jsx:'automatic',target:['es2022'],define:{'process.env.NODE_ENV':'"production"'}})
const fonts=['manrope','space-grotesk']
for(const name of fonts)copyFileSync('node_modules/@fontsource-variable/'+name+'/files/'+name+'-latin-wght-normal.woff2','dist/'+name+'.woff2')
const licenses=[...fonts.map(name=>'@fontsource-variable/'+name),'react','react-dom','scheduler','lucide-react'].map(p=>p+'\n'+readFileSync('node_modules/'+p+'/LICENSE','utf8')).join('\n')
writeFileSync('dist/NOTICE.txt',licenses)

// Build the existing WebGL renderer separately so only camera viewers load the arena geometry.
const labSource=name=>readFileSync('../tools/lab/public/'+name+'.js','utf8')
// Refresh the static plaza after editing lobby.rs via node build.mjs --lobby.
if(process.argv.includes('--lobby')){
 const {execFileSync}=await import('node:child_process')
 const {resolve}=await import('node:path')
 const {unlinkSync}=await import('node:fs')
 const exe=resolve('dist',process.platform==='win32'?'lobby-export.exe':'lobby-export')
 const source=`#[path="../plugins/practice/src/lobby.rs"] mod lobby;
 fn main(){for ([x,y,z],block) in lobby::build(){
 println!("{} {} {} {}",x,y-lobby::SPAWN[1] as i32,z,block);
 }}`
 execFileSync('rustc',['--edition=2024','-','-o',exe],{input:source})
 let output
 try{output=execFileSync(exe,[],{encoding:'utf8',maxBuffer:32*1024*1024})}finally{unlinkSync(exe)}
 const palette=JSON.parse(labSource('geometry').split('= ')[1].split(';')[0]).palette
 const colors=readFileSync('../tools/lab/render-maps.mjs','utf8').split('const colors={')[1].split('};')[0]
 const blocks=new Map([...colors.matchAll(/(\w+):'(\w+)'/g)].map(([,name,color])=>[name,palette.indexOf(color)]))
 const bytes=[]
 for(const line of output.trim().split(/\r?\n/)){
  const [x,y,z,name]=line.split(' '),shade=blocks.get(name)
  if(!(shade>=0)||[x,y,z].some(v=>v< -128||v>127))throw Error(line)
  bytes.push(+x+128,+y+128,+z+128,shade)
 }
 writeFileSync('src/lobby.json',JSON.stringify(Buffer.from(bytes).toString('base64'))+'\n')
}
const renderer=[labSource('geometry'),'geometry.lobby='+readFileSync('src/lobby.json','utf8')+';', labSource('art'),
 'export function createCamera(root,replayClock){const $=id=>root.querySelector("#"+id),surface=$("view");let hits=[];',
 labSource('camera'),
 'return {...FightCamera,dispose(){FightCamera.stop(); $("stage").getContext("webgl")?.getExtension("WEBGL_lose_context")?.loseContext()}}}'].join('\n')
await build({stdin:{contents:renderer},bundle:true,minify:true,format:'esm',target:'es2022',outfile:'dist/camera.js'})
