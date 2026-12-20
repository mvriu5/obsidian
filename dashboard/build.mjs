import {build} from 'esbuild'
import {readFileSync,writeFileSync,mkdirSync,copyFileSync} from 'node:fs'
mkdirSync('dist',{recursive:true})
await build({entryPoints:['src/app.jsx'],external:['*.woff2'],bundle:true,minify:true,legalComments:'inline',outfile:'dist/app.js',jsx:'automatic',target:['es2022'],define:{'process.env.NODE_ENV':'"production"'}})
const fonts=['manrope','space-grotesk']
for(const name of fonts)copyFileSync('node_modules/@fontsource-variable/'+name+'/files/'+name+'-latin-wght-normal.woff2','dist/'+name+'.woff2')
const licenses=[...fonts.map(name=>'@fontsource-variable/'+name),'react','react-dom','scheduler','lucide-react'].map(p=>p+'\n'+readFileSync('node_modules/'+p+'/LICENSE','utf8')).join('\n')
writeFileSync('dist/NOTICE.txt',licenses)
