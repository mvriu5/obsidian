import test from 'node:test';
import assert from 'node:assert/strict';
import {settings} from './sandbox.mjs';
import {handler} from './main.mjs';

async function fixture(managed, url, headers={}, standalone=false) {
  const result={};
  await handler({},managed,standalone)({
    url, method:'GET',headers:{host:'127.0.0.1:8765',...headers}
  }, {
    writeHead(status,h){Object.assign(result,{status,headers:h})},
    end(body=""){result.body=body.toString()}
  });
  return result;
}

test('only the managed embedded page can be framed by the local dashboard',async()=>{
  const embed=await fixture(true,'/embedded');
  assert.equal(embed.status,200);
  assert.match(embed.body,/<body class="embedded">/);
  assert.match(embed.headers['Content-Security-Policy'],/frame-ancestors http:\/\/127\.0\.0\.1:8766;/);
  assert.equal(embed.headers['Cross-Origin-Resource-Policy'],'same-site');
  for(const managed of [false,true]) {
    const home=await fixture(managed,'/');
    assert.equal(home.status,200);
    assert.match(home.headers['Content-Security-Policy'],/frame-ancestors 'none';/);
    assert.doesNotMatch(home.body,/<body class="embedded">/);
  }
  assert.equal((await fixture(false,'/embedded')).status,403);
  assert.equal((await fixture(true,'/embedded',{host:'bad.example'})).status,403);
  assert.equal((await fixture(true,'/api/state',{origin:'http://127.0.0.1:8766','x-lab':'1'})).status,403);
});

test('Start-Lab opens the sandbox dashboard and embeds its own tools',async()=>{
  assert.match(settings(25566,true),/dashboard_port=8767/);
  assert.match(settings(25566),/dashboard_port=0/);
  const get=path=>fixture(false,path,{},true);
  const home=await get('/');
  assert.equal(home.status,302);
  assert.equal(home.headers.Location,'http://127.0.0.1:8767/');
  const frame=await get('/embedded');
  assert.match(frame.headers['Content-Security-Policy'],/frame-ancestors http:\/\/127\.0\.0\.1:8767;/);
  assert.match(frame.body,/<body class="embedded">/);
  assert.match((await get('/tools')).body,/id="addOpen"/);
  for(const name of ['manrope','space-grotesk']){
    const font=await get('/'+name+'.woff2');
    assert.equal(font.headers['Content-Type'],'font/woff2');
    assert.ok(font.body.startsWith('wOF2'));
  }
});
