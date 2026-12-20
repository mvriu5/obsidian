import {createServer} from 'node:http';
import {readFile} from 'node:fs/promises';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {pathToFileURL} from 'node:url';
import {snapshot} from './monitor.mjs';
import {Lab} from './lab.mjs';
import {Sandbox,labDashboardPort,labDashboardUrl} from './sandbox.mjs';

const host='127.0.0.1', port=8765, origin='http://'+host+':'+port;
const files=new Map([['/',['index.html','text/html']],['/app.js',['app.js','text/javascript']],['/style.css',['style.css','text/css']]]);

files.set('/series.js',['series.js','text/javascript']);
files.set('/tools',['index.html','text/html']);
for(const font of ['manrope','space-grotesk']) files.set('/'+font+'.woff2',['../../../dashboard/dist/'+font+'.woff2','font/woff2']);
files.set('/atlas.js',['atlas.js','text/javascript']);
for(const file of ['geometry.js','camera.js','replay.js']) files.set('/'+file,[file,'text/javascript']);
files.set('/art.js',['art.js','text/javascript']);
for(let i=0;i<11;i++) for(const suffix of ['','-top']) {
  const file='map-'+i+suffix+'.png';
  files.set('/'+file,[file,'image/png']);
}
export function handler(lab, managed=false, standalone=false) {
  return async (req,res)=>{
    const bridge=(managed||standalone) && (['/series','/sandbox-series','/camera-feed'].includes(req.url));
    const embed=bridge||((managed||standalone) && req.url==='/embedded');
    const sandboxFrame=standalone||req.url==='/camera-feed'||req.url==='/sandbox-series';
    const dashboardPort=sandboxFrame?labDashboardPort:Number(process.env.OBSIDIAN_DASHBOARD_PORT);
    const parent=embed?"http://127.0.0.1:"+(Number.isInteger(dashboardPort)&&dashboardPort>0&&dashboardPort<=65535?dashboardPort:8766):"'none'";
    const send=(status,value,type='application/json')=>{
      res.writeHead(status,{
        'Content-Type':type==='image/png'||type==='font/woff2'?type:type+'; charset=utf-8','Cache-Control':type==='image/png'?'private, max-age=3600':'no-store',
        'Content-Security-Policy':"default-src 'self'; frame-ancestors "+parent+"; base-uri 'none'; form-action 'none'; object-src 'none'",
        'X-Content-Type-Options':'nosniff','Cross-Origin-Resource-Policy':embed?'same-site':'same-origin'
      });
      res.end(type==='application/json'?JSON.stringify(value):value);
    };
    try {
      if(req.headers.host!==host+':'+port || (req.headers.origin && req.headers.origin!==origin))
        return send(403,{error:'Ungültige Herkunft.'});
      if(req.method==='GET' && standalone && req.url==='/') {
        res.writeHead(302,{Location:labDashboardUrl+'/','Cache-Control':'no-store'});
        return res.end();
      }
      if(req.method==='GET' && bridge)
        return send(200,'<!doctype html><body data-parent="'+parent+'"><script src="/series.js"></script></body>','text/html');
      if(req.method==='GET' && embed) {
        const html=await readFile(new URL('./public/index.html',import.meta.url),'utf8');
        return send(200,html.replace('<body>','<body class="embedded">'),'text/html');
      }
      if(req.method==='GET' && files.has(req.url)) {
        const [file,type]=files.get(req.url);
        return send(200,await readFile(new URL('./public/'+file,import.meta.url)),type);
      }
      if(req.headers['x-lab']!=='1') return send(403,{error:'Lab-Header fehlt.'});
      if(req.method==='GET' && req.url==='/api/camera'){
        const {players,guests}=snapshot(lab.players.values());
        return send(200,[...players,...guests].filter(p=>p.arena));
      }
      if(req.method==='GET' && req.url==='/api/series')
        return send(200,{run:lab.run,ready:lab.server.ready,manual:lab.run?.running?0:lab.players.size});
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
  const standalone=!managed && process.argv.includes("--dashboard");
  const url=standalone?labDashboardUrl:origin;
  const web=createServer({requestTimeout:10000},handler(lab,managed,standalone));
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
    await sandbox.start(text=>lab.log(text),stop,standalone||managed);
    if(closing) return;
    timer=setInterval(()=>lab.tick(),50);
    if(managed) console.log('OBSIDIAN_LAB_READY');
    console.log('Practice Lab   '+url+'\nMinecraft      '+host+':'+sandbox.port+
      '\nTestdaten      '+sandbox.dir+'\nStrg+C beendet Dashboard und Testserver.');
    if(process.platform==='win32' && process.argv.includes('--open')) {
      spawn('explorer.exe',[url],{windowsHide:true,stdio:'ignore'}).on('error',()=>console.log(url)).unref();
    }
  } catch(e) {await stop(e.message);}
}
if(process.argv[1] && import.meta.url===pathToFileURL(process.argv[1]).href) {
  if(process.argv[2]==='--launch') await launch();
  else console.log('Zum bewussten Start: node tools/lab/main.mjs --launch [--open]');
}
