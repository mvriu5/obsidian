import test from 'node:test';
import assert from 'node:assert/strict';
import {Lab} from './lab.mjs';
import {settings} from './sandbox.mjs';
import {handler} from './main.mjs';

async function fixture(managed, url, headers={}, standalone=false) {
  const result={};
  await handler(new Lab({ready:true}),managed,standalone)({
    url, method:'GET',headers:{host:'127.0.0.1:8765',...headers}
  }, {
    writeHead(status,h){Object.assign(result,{status,headers:h})},
    end(body=""){result.body=body.toString()}
  });
  return result;
}

test('legacy UI is retired and the launcher redirects to Rust',async()=>{
  assert.match(settings(25566,true),/dashboard_port=8767/);
  assert.match(settings(25566),/dashboard_port=0/);
  for(const path of ['/tools','/embedded','/app.js','/style.css','/replay.js']){
    assert.equal((await fixture(true,path)).status,403);
  }
  const redirect=await fixture(false,'/',{},true);
  assert.equal(redirect.status,302);
  assert.equal(redirect.headers.Location,'http://127.0.0.1:8767/');
  assert.equal((await fixture(true,'/controls',{host:'bad.example'})).status,403);
  assert.equal((await fixture(true,'/api/state',{origin:'http://127.0.0.1:8766','x-lab':'1'})).status,403);
  const rec=await fixture(true,'/api/record',{'x-lab':'1'});
  assert.equal(rec.status,200);
  assert.ok(!('reports' in JSON.parse(rec.body)));
});

test('series bridge limits each frame to the intended dashboard',async()=>{
  for(const [managed,standalone,path,port] of [[true,false,'/controls',8766],[false,true,'/sandbox-controls',8767],[true,false,'/series',8766],[true,false,'/camera-feed',8767],[true,false,'/sandbox-series',8767],[false,true,'/sandbox-series',8767]]) {
    const page=await fixture(managed,path,{},standalone);
    assert.ok(page.body.includes('data-parent="http://127.0.0.1:'+port+'"'));
    assert.ok(page.headers['Content-Security-Policy'].includes('frame-ancestors http://127.0.0.1:'+port+';'));
  }
  assert.equal((await fixture(false,'/series')).status,403);
  assert.equal((await fixture(true,'/api/series')).status,403);
});
test('a stale stop cannot cancel the next series',async()=>{
  const lab=new Lab({ready:true});
  lab.run={running:true,started:'current'};
  lab.controller=new AbortController();
  await assert.rejects(lab.action({action:'stop',started:'previous'}),/bereits beendet/);
  assert.equal(lab.controller.signal.aborted,false);
  await lab.action({action:'stop',started:'current'});
  assert.equal(lab.controller.signal.aborted,true);
});

test('camera and series feeds avoid full reports and require local headers',async()=>{
  for(const path of ['/api/series','/api/camera']){
    assert.equal((await fixture(true,path)).status,403);
    const result=await fixture(true,path,{'x-lab':'1'});
    assert.equal(result.status,200);
    assert.deepEqual(JSON.parse(result.body),path==='/api/camera'?[]:{run:null,manual:0,ready:true});
  }
});
