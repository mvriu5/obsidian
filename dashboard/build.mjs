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
const renderer=[labSource('geometry'), labSource('art'),
 'export function createCamera(root,replayClock){const $=id=>root.querySelector("#"+id),surface=$("view");let hits=[];',
 labSource('camera'),
 'return {...FightCamera,dispose(){FightCamera.stop(); $("stage").getContext("webgl")?.getExtension("WEBGL_lose_context")?.loseContext()}}}'].join('\n')
await build({stdin:{contents:renderer},bundle:true,minify:true,format:'esm',target:'es2022',outfile:'dist/camera.js'})
