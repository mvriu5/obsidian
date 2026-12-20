// Isolated startup, operator permissions, recovery and online-mode preflight.
// No Minecraft clients, external webhooks, profile lookups or production worlds.
import assert from 'node:assert/strict'
import {spawn} from 'node:child_process'
import {randomUUID} from 'node:crypto'
import {mkdtempSync,readFileSync,writeFileSync,readdirSync,statSync,existsSync} from 'node:fs'
import {createServer} from 'node:net'
import {tmpdir} from 'node:os'
import {resolve,join} from 'node:path'
import {setTimeout as delay} from 'node:timers/promises'

const exe=resolve(process.argv[2]||('target/release/obsidian'+(process.platform==='win32'?'.exe':'')))
assert(statSync(exe).isFile())
const dir=mkdtempSync(join(tmpdir(),'obsidian-preflight-'))
console.log('Temporary server',dir)
const env=Object.fromEntries(Object.entries(process.env).filter(([k])=>!k.toUpperCase().startsWith('OBSIDIAN_')))
const admin=randomUUID(),mod=randomUUID()
Object.assign(env,{OBSIDIAN_DASHBOARD_ADMIN_KEY:admin,OBSIDIAN_DASHBOARD_MOD_KEY:mod,OBSIDIAN_OFFLINE_SKINS:'0'})
async function port(){
  const s=createServer()
  await new Promise((ok,no)=>s.once('error',no).listen(0,'127.0.0.1',ok))
  const p=s.address().port
  await new Promise(ok=>s.close(ok))
  return p
}
const game=await port()
let web=await port()
while(web===game)web=await port()
const url='http://127.0.0.1:'+web
const config=join(dir,'obsidian.toml')
writeFileSync(config,`port = ${game}
local_admin = false
pvp = true
reach = 3.0
[network]
bind = "127.0.0.1"
online_mode = true
dashboard_port = ${web}
[practice]
enabled = true
lobby = true
[combat]
horizontal=0.4
vertical=0.4
vertical_limit=0.4
sprint_horizontal=0.5
`)
async function until(test){
  for(let i=0;i<100;i++){const value=await test();if(value)return value;await delay(200)}
  throw Error('Timed out waiting for isolated server')
}
async function run(recovery){
  const child=spawn(exe,[],{cwd:dir,env,windowsHide:true})
  const done=new Promise((ok,no)=>child.on('error',no).on('exit',ok))
  let log='',session='',token=''
  for(const s of [child.stdout,child.stderr])s.on('data',d=>{log=(log+d).slice(-4096)})
  const request=async(path='/api/state',payload)=>{
    const r=await fetch(url+path,{method:payload?'POST':'GET',redirect:'error',headers:{
      Origin:url,'Content-Type':'application/json','X-Obsidian-Token':token,'X-Obsidian-Session':session
    },body:JSON.stringify(payload),signal:AbortSignal.timeout(6000)})
    return r.json()
  }
  const act=(action,args={})=>request('/api/action',{action,...args})
  try{
    const state=await until(async()=>{
      if(child.exitCode!=null)throw Error(log)
      const s=await request().catch(()=>null)
      return s?.operations&&s
    })
    assert(state.onlineMode&&state.port===game&&state.players.length===0)
    assert.equal(state.operations.role,'viewer')
    assert(!state.management)
    token=state.token
    assert.equal((await request('/api/items')).ok,false)
    session=(await act('login',{key:mod})).session
    assert.equal((await request()).operations.role,'moderator')
    for(const action of ['restoreBackup','inventory','config','plugin','backup','rollback']){
      assert.equal((await act(action)).ok,false)
    }
    session=(await act('login',{key:admin})).session
    const live=await request()
    assert.equal(live.operations.role,'admin')
    assert((await request('/api/items')).length>10)
    assert(live.management.config)
    if(recovery){
      assert(readdirSync(join(dir,'crash-reports')).some(n=>n.startsWith('watchdog-')))
      assert.equal(live.management.config.reach,3)
    }else{
      const changed=await act('config',{...live.management.config,revision:live.management.revision,reach:3.1})
      assert(changed.ok,JSON.stringify(changed))
      await until(async()=>(await request()).management.config.reach===3.1)
      assert((await act('rollback',{revision:(await request()).management.revision})).ok)
      assert((await act('backup')).ok)
      const backup=await until(async()=>(await request()).management.backups[0])
      assert((await act('restoreBackup',{name:backup.name})).ok)
      const root=join(dir,'restores')
      await until(()=>existsSync(root)&&readdirSync(root).some(n=>n.startsWith('obsidian-')&&existsSync(join(root,n,'worlds/practice.sqlite3'))))
    }
    assert((await act('logout')).ok)
    assert.equal((await request()).operations.role,'viewer')
  }finally{
    if(child.exitCode==null)child.stdin.end('stop\n')
    assert.equal(await done,0,log)
  }
}
await run(false)
const marker=join(dir,'worlds/.obsidian-session.tmp')
assert.equal(readFileSync(marker).length,0)
writeFileSync(marker,'simulated interrupted session')
await run(true)
assert.equal(readFileSync(marker).length,0)
console.log('PASS online-mode boot, role checks, config, rollback, backup, restore, interrupted-session detection and clean restart')
