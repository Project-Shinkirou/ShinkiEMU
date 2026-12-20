import {state,editRows} from './storage.js'

const key = 'luau-extensions-v1'
const changes = new BroadcastChannel(key)
const active = new Map()
function stop(id) {
  if (textSession) textSession.disabled.add(id)
  active.get(id)?.()
  active.delete(id)
}
changes.onmessage = e => stop(e.data)
function vm() {
  const worker = new Worker('extension-worker.js',{type:'module'})
  let timer, rejectPending
  const terminate = () => {
    clearTimeout(timer)
    worker.terminate()
    rejectPending?.(Error('Extension stopped'))
    rejectPending = null
  }
  function run(request, bytes) {
    return new Promise((resolve,reject) => {
      rejectPending = reject
      timer = setTimeout(() => { terminate(); reject(Error('Extension timed out')) },15000)
      worker.onmessage = ({data}) => {
        clearTimeout(timer)
        rejectPending = null
        if (data.error) reject(Error(data.error))
        else resolve(data.result)
      }
      worker.onerror = e => { terminate(); reject(Error(e.message)) }
      worker.postMessage({request,bytes})
    })
  }
  return {terminate,run}
}
async function bounded(url, limit) {
  if (url.protocol !== 'https:' || url.username || url.password) throw Error('HTTPS required')
  const res = await fetch(url,{credentials:'omit',redirect:'error'})
  if (!res.ok || !res.body) throw Error('HTTP '+res.status)
  const data = new Uint8Array(limit)
  let n = 0
  const reader=res.body.getReader()
  for (;;) {
    const {value,done}=await reader.read()
    if (done) return data.slice(0,n)
    if (n+value.length>limit) {await reader.cancel(); throw Error('Extension too large')}
    data.set(value,n); n+=value.length
  }
}
export async function installExtension(id,source) {
  const worker=vm()
  try {
    let bytes,sha256
    if (source instanceof URL) {
      const entry=await worker.run({op:'catalog',id},await bounded(source,262144))
      const url=new URL(entry.url,source)
      if (url.origin!==source.origin) throw Error('Invalid asset origin')
      sha256=entry.sha256
      bytes=await bounded(url,4194304)
    } else if (source instanceof File) {
      if(source.size>4194304) throw Error('Extension too large')
      bytes=new Uint8Array(await source.arrayBuffer())
    } else bytes=source
    const old=(await state(key))??[]
    const record=await worker.run({op:'install',id,sha256,old},bytes)
    await editRows(key,rows=>{
      const i=rows.findIndex(e=>e.id===id)
      const prior=old.find(e=>e.id===id)
      if(rows[i]?.sha256!==prior?.sha256 || rows[i]?.generation!==prior?.generation ||
        rows[i]?.enabled!==prior?.enabled || rows.length!==old.length) throw Error('Extension list changed')
      if(i<0) rows.push(record)
      else rows[i]=record
    })
  } finally {worker.terminate()}
}
export async function enableExtension(id,enabled) {
  await editRows(key, rows=>{
    const entry=rows.find(e=>e.id===id)
    if(!entry) throw Error('Unknown extension')
    if (!enabled && entry.enabled) entry.generation++
    entry.enabled=enabled
  })
  if(!enabled) {stop(id);changes.postMessage(id)}
}
let textSession
const service = 'shinki.emu.async_text@1'

export async function translateBatch(input, translate) {
  const session = textSession
  if (!session) return
  const entries = (await session.entries).filter(e => !session.disabled.has(e.id))
  const providers = (await session.entries).filter(e => e.enabled && e.provides?.[service])
  if (providers.length > 1) throw Error('Ambiguous translation provider')
  if (!providers.length && !session.official) {
    const loader=vm()
    session.official=loader.run({op:'official'}).finally(()=>loader.terminate())
  }
  const entry = providers[0] ?? await session.official
  const valid = () => !session.signal.aborted && !session.disabled.has(entry.id) && !entries.some(e=>e.enabled && session.disabled.has(e.id))
  if (!valid()) return
  const worker = vm()
  const stopWorker = () => worker.terminate()
  session.signal.addEventListener('abort', stopWorker, {once:true})
  try {
    let call = await worker.run({op:'start',service,entries,extension:entry,names:['host.translate'],input})
    while (valid() && !call.done) {
      if (call.name !== 'host.translate' || (typeof call.args?.text !== 'string' && !Array.isArray(call.args?.items))) throw Error('Invalid translation call')
      const value = await translate(call.args)
      if (!valid()) return
      call = await worker.run({op:'reply',value})
    }
    if (valid() && call.value && Object.keys(call.value).length===input.items.length &&
        input.items.every(({id})=>typeof call.value[id]==='string' && !call.value[id].includes('\0'))) return call.value
  } finally {
    session.signal.removeEventListener('abort',stopWorker)
    worker.terminate()
  }
}
export async function launchExtensions(game,names,signal) {
  const session = {signal, disabled:new Set(),entries:state(key).then(v=>v??[])}
  textSession=session
  signal.addEventListener('abort',()=>{ if(textSession===session)textSession=null },{once:true})
  const entries=await session.entries
  session.names=names
  session.game=game
  for(const entry of entries.filter(e=>e.enabled)) {
    if(signal.aborted) return
    if(!session.disabled.has(entry.id)) await runHook(session,entry,entries)
  }
}

export async function actionNames() {
  const session=textSession
  if(!session)return []
  const entries=await session.entries
  return entries.filter(e=>e.enabled&&!session.disabled.has(e.id))
    .flatMap(e=>Object.keys(e.provides??{})).filter(k=>/^action\.[\w.-]{1,64}@1$/.test(k))
}

export async function invokeAction(name) {
  const session=textSession
  if(!session||!/^action\.[\w.-]{1,64}@1$/.test(name))return
  const entries=(await session.entries).filter(e=>e.enabled&&!session.disabled.has(e.id))
  const providers=entries.filter(e=>e.provides?.[name])
  if(providers.length!==1 || session.signal.aborted) return
  await runHook(session,providers[0],entries,name)
}

async function runHook(session,entry,entries,action) {
    const {names,game,signal}=session
    if(active.has(entry.id)||signal.aborted||session.disabled.has(entry.id))return
    const instance=vm()
    let pending
    const cancel=()=>{
      pending?.(Error('Extension stopped'))
      instance.terminate()
    }
    active.set(entry.id,cancel)
    signal.addEventListener('abort',cancel,{once:true})
    try {
      let call=await instance.run({op:'start',extension:entry,names,service:action,entries,input:{}})
      while(call && !call.done && !signal.aborted && active.get(entry.id)===cancel) {
        const channel=new MessageChannel()
        const packet=await new Promise((resolve,reject)=>{
          pending=reject
          channel.port1.onmessage=e=>resolve(e.data)
          game.postMessage({type:'extension-call',call},[channel.port2])
        }).finally(()=>{pending=null;channel.port1.close()})
        if(active.get(entry.id)!==cancel) break
        call=await instance.run({op:'reply',...packet})
      }
    } catch(e) {
      if(!signal.aborted && active.get(entry.id)===cancel) console.warn('Luau',entry.id,String(e))
    } finally {
      signal.removeEventListener('abort',cancel)
      if(active.get(entry.id)===cancel) active.delete(entry.id)
      instance.terminate()
    }
}

// Native controls live in the desktop CLI. The browser uses the same package
// parser and updates IndexedDB in a single transaction.
export function bindExtensions(installed, language) {
  const el=id=>document.getElementById(id)
  const dialog=el('luau-dialog')
  const t=(zh,ja,en)=>({zh,ja}[language()]??en)
  const report=e=>{el('luau-error').textContent=String(e)}
  const run=action=>async()=>{
    el('luau-error').textContent=''
    try {await action();await draw()} catch(e){report(e)}
  }
  async function draw(){
    const list=el('luau-list')
    list.replaceChildren()
    for(const item of await state(key)??[]){
      const label=document.createElement('label')
      const check=document.createElement('input')
      check.type='checkbox'
      check.checked=item.enabled
      check.onchange=run(()=>enableExtension(item.id,check.checked))
      label.append(check,document.createTextNode(item.id))
      list.append(label)
    }
    for (const core of installed.values()) {
      for(const [id,bytes] of Object.entries(core.bundled??{})){
        const button=document.createElement('button')
        button.type='button'
        button.textContent=t('安装','インストール','Install')+' · '+core.entry.plugin_id+' / '+id
        button.onclick=run(()=>installExtension(id,bytes))
        list.append(button)
      }
    }
  }
  el('luau').onclick=()=>{
    el('luau-info').textContent=t('仅启用可信扩展。扩展可调用核心公开的全部回调。启用和更新下次启动游戏生效，禁用立即生效。','信頼する拡張機能のみ有効にしてください。コアの全公開機能にアクセスできます。有効化と更新は次回起動時、無効化は即時に反映します。','Only enable trusted extensions. They can call every exposed core function. Enable and update on next launch. Disable immediately.')
    el('luau-file').textContent=t('导入文件','ファイルを追加','Import file')
    el('luau-fetch').textContent=t('从目录安装','カタログから追加','Install from catalog')
    el('luau-error').textContent=''
    draw().catch(report)
    dialog.showModal()
  }
  el('luau-file').onclick=()=>el('luau-picker').click()
  el('luau-picker').onchange=run(async()=>{
    const file=el('luau-picker').files[0]
    if(!file)return
    el('luau-picker').value=''
    const id=el('luau-id').value.trim()||file.name.replace(/\.(luau|zip)$/i,'')
    await installExtension(id,file)
  })
  el('luau-fetch').onclick=run(()=>installExtension(el('luau-id').value.trim(),new URL(el('luau-url').value)))
}
