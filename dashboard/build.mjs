import {build} from 'esbuild'
import {readFileSync,writeFileSync,mkdirSync} from 'node:fs'
mkdirSync('dist',{recursive:true})
await build({entryPoints:['src/app.jsx'],bundle:true,minify:true,legalComments:'inline',outfile:'dist/app.js',jsx:'automatic',target:['es2022'],define:{'process.env.NODE_ENV':'"production"'}})
const licenses=['react','react-dom','scheduler','lucide-react'].map(p=>p+'\n'+readFileSync('node_modules/'+p+'/LICENSE','utf8')).join('\n')
writeFileSync('dist/NOTICE.txt',licenses)
