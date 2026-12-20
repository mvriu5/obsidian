import {createServer} from 'node:http';
import {readFile} from 'node:fs/promises';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {pathToFileURL} from 'node:url';
import {Lab} from './lab.mjs';
import {Sandbox} from './sandbox.mjs';

const host='127.0.0.1', port=8765, origin='http://'+host+':'+port;
const files=new Map([['/',['index.html','text/html']],['/app.js',['app.js','text/javascript']],['/style.css',['style.css','text/css']]]);

files.set('/atlas.js',['atlas.js','text/javascript']);
for(const file of ['geometry.js','camera.js','replay.js']) files.set('/'+file,[file,'text/javascript']);
files.set('/art.js',['art.js','text/javascript']);
for(let i=0;i<11;i++) for(const suffix of ['','-top']) {
  const file='map-'+i+suffix+'.png';
  files.set('/'+file,[file,'image/png']);
}
export function handler(lab, managed=false) {
  return async (req,res)=>{
    const embed=managed && req.url==='/embedded';
    const dashboardPort=Number(process.env.OBSIDIAN_DASHBOARD_PORT);
    const parent=embed?"http://127.0.0.1:"+(Number.isInteger(dashboardPort)&&dashboardPort>0&&dashboardPort<=65535?dashboardPort:8766):"'none'";
    const send=(status,value,type='application/json')=>{
      res.writeHead(status,{
        'Content-Type':type==='image/png'?type:type+'; charset=utf-8','Cache-Control':type==='image/png'?'private, max-age=3600':'no-store',
        'Content-Security-Policy':"default-src 'self'; frame-ancestors "+parent+"; base-uri 'none'; form-action 'none'; object-src 'none'",
        'X-Content-Type-Options':'nosniff','Cross-Origin-Resource-Policy':embed?'same-site':'same-origin'
      });
      res.end(type==='application/json'?JSON.stringify(value):value);
    };
    try {
      if(req.headers.host!==host+':'+port || (req.headers.origin && req.headers.origin!==origin))
        return send(403,{error:'Ungültige Herkunft.'});
      if(req.method==='GET' && embed) {
        const html=await readFile(new URL('./public/index.html',import.meta.url),'utf8');
        return send(200,html.replace('<body>','<body class="embedded">'),'text/html');
      }
      if(req.method==='GET' && files.has(req.url)) {
        const [file,type]=files.get(req.url);
        return send(200,await readFile(new URL('./public/'+file,import.meta.url)),type);
      }
      if(req.headers['x-lab']!=='1') return send(403,{error:'Lab-Header fehlt.'});
      if(req.method==='GET' && req.url==='/api/state') return send(200,lab.state());
      if(req.method!=='POST' || req.url!=='/api/action') return send(404,{error:'Unbekannter Pfad.'});
      if(req.headers.origin!==origin || req.headers['content-type']!=='application/json')
        return send(403,{error:'Nur lokale Dashboard-Aktionen erlaubt.'});
      let size=0;
      const parts=[];
      for await(const part of req) {
        size+=part.length;
        if(size>2048) return send(413,{error:'Anfrage zu groß.'});
        parts.push(part);
      }
      await lab.action(JSON.parse(Buffer.concat(parts).toString('utf8')));
      send(200,{ok:true});
    } catch(e) {send(400,{error:e.message});}
  };
}

async function launch() {
  const sandbox=new Sandbox(), lab=new Lab(sandbox);
  const managed=process.argv.includes('--managed');
  const web=createServer({requestTimeout:10000},handler(lab,managed));
  let timer,closing=false;
  async function stop(error) {
    if(closing) return;
    closing=true;
    if(error) {console.error(error);process.exitCode=1;}
    clearInterval(timer);
    web.close();
    web.closeAllConnections();
    if(managed) process.stdin.destroy();
    try { await lab.shutdown(); } finally { await sandbox.stop(); }
  }
  process.on('SIGINT',()=>stop());
  process.on('SIGTERM',()=>stop());
  if(managed) {
    // This private pipe belongs to the spawning server. EOF handles both
    // deliberate stops and unexpected parent exit without polling by PID.
    process.stdin.once('end',()=>stop());
    process.stdin.once('error',()=>stop());
    process.stdin.resume();
  }
  try {
    web.listen(port,host);
    await once(web,'listening');
    if(closing) return;
    await sandbox.start(text=>lab.log(text),stop);
    if(closing) return;
    timer=setInterval(()=>lab.tick(),50);
    if(managed) console.log('OBSIDIAN_LAB_READY');
    console.log('Practice Lab   '+origin+'\nMinecraft      '+host+':'+sandbox.port+
      '\nTestdaten      '+sandbox.dir+'\nStrg+C beendet Dashboard und Testserver.');
    if(process.platform==='win32' && process.argv.includes('--open')) {
      spawn('explorer.exe',[origin],{windowsHide:true,stdio:'ignore'}).on('error',()=>console.log(origin)).unref();
    }
  } catch(e) {await stop(e.message);}
}
if(process.argv[1] && import.meta.url===pathToFileURL(process.argv[1]).href) {
  if(process.argv[2]==='--launch') await launch();
  else console.log('Zum bewussten Start: node tools/lab/main.mjs --launch [--open]');
}
