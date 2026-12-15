import init, {
  boot,
  render,
  newer,
  source_url,
  resolve_core,
} from './pkg/shinki_emu_manager_web.js'
import { official, local, latest, install } from './catalog.js'
import { state, list, mount } from './storage.js'
import { play } from './player.js'
const $ = (id) => document.getElementById(id)
const status = (text) => ($('status').textContent = text)
const report = (e) => status(e.name === 'AbortError' ? '' : String(e))
const games = (await state('games')) ?? []
const sources = (await state('sources')) ?? [
  {
    id: 'official',
    official: true,
    name: 'ShinkiEMU',
    url: official,
    enabled: true,
  },
  { id: local, name: 'Web • Experimental', url: local, enabled: true },
]
for (const game of games)
  if (!game.settings) game.settings = { gbk: game.gbk, silent: game.silent }
const temp = new Map()
let captionAuth
let download,
  playing = false
const installed = new Map((await state('cores-v4')) ?? [])
const inventory = () => Array.from(installed.values(), (c) => c.entry)
const saveInventory = () => state('cores-v4', [...installed])
const choose = (g) =>
  installed.get(
    resolve_core(JSON.stringify(g?.hits ?? []), JSON.stringify(inventory())),
  )
for (const source of sources) delete source.loading
const language = navigator.language.split('-')[0]
const trustText = {
  zh: '核心可读取或更改授权目录，并可访问同源数据和网络。只安装可信来源的核心。',
  ja: 'コアは許可したフォルダー、同一オリジンのデータ、ネットワークにアクセスできます。信頼する提供元のみ許可してください。',
  en: 'Cores can read and modify the entire granted folder and access same-origin data and the network. Install only from a trusted source.',
}
const warning = trustText[language] ?? trustText.en
const guide = {
  zh: '实验版 · 桌面 Chrome / Edge。先在「核心」中安装核心，再从游戏库选择本地游戏目录。商店、补丁及滤镜尚未接入。备份存档后再授权，使用退出按钮完成写入。',
  ja: '実験版 · デスクトップ Chrome / Edge。コアをインストールしてゲームフォルダーを選択してください。ストア、パッチ、フィルターは未対応です。セーブをバックアップし、終了ボタンで保存を完了してください。',
  en: 'Experimental · Desktop Chrome / Edge. Install a core in Cores, then select your game folder in Library. Store, patches and filters are unavailable. Back up saves and use Exit to finish writing.',
}
$('help').onclick = (e) => {
  e.preventDefault()
  alert((guide[language] ?? guide.en) + '\n\n' + warning)
}
$('exit').textContent = { zh: '退出', ja: '終了' }[language] ?? 'Exit'
$('export').textContent =
  { zh: '导出存档', ja: 'セーブを書き出す' }[language] ?? 'Export saves'
function draw() {
  render(
    JSON.stringify({
      games,
      now: Date.now(),
      installed: inventory(),
      origins: Object.fromEntries(
        [...installed].map(([k, c]) => [k, c.source]),
      ),
      sources,
    }),
  )
  // Wake the Winit event loop after an asynchronous file picker or download.
  window.dispatchEvent(new Event('resize'))
}
async function refresh() {
  await Promise.all(
    sources
      .filter((s) => s.enabled)
      .map(async (s) => {
        try {
          s.entries = await latest(s)
          s.status = 'ready'
          s.error = ''
        } catch (e) {
          s.status = 'error'
          s.error = String(e)
        }
      }),
  )
  await state('sources', sources)
  draw()
}
async function downloadCore(source, plugin) {
  const entry = source?.entries?.find((row) => row.plugin_id === plugin)
  if (download || !source?.enabled || !entry)
    throw Error('No available Web core')
  const core = installed.get(plugin)
  if (
    core?.source === source.id &&
    !newer(JSON.stringify(entry), JSON.stringify(core.entry))
  )
    return
  if (
    !confirm(
      warning + '\n\n' + plugin + ' • ' + entry.version + '\n' + source.url,
    )
  )
    return
  download = new AbortController()
  source.loading = plugin
  draw()
  try {
    const next = await install(source, entry, download.signal)
    download.signal.throwIfAborted()
    if (!source.enabled || !sources.includes(source)) return
    installed.set(plugin, next)
    try {
      await saveInventory()
    } catch (e) {
      if (core) installed.set(plugin, core)
      else installed.delete(plugin)
      throw e
    }
  } finally {
    download = null
    delete source.loading
    draw()
  }
}
function recognize(entries) {
  const worker = new Worker('probe.js', { type: 'module' })
  return new Promise((resolve, reject) => {
    worker.onmessage = ({ data }) =>
      data.error ? reject(Error(data.error)) : resolve(data.hits)
    worker.onerror = (e) => reject(Error(e.message))
    worker.postMessage(entries)
  }).finally(() => worker.terminate())
}
async function add(handle, files) {
  const entries = handle ? await list(handle) : files
  const hits = await recognize(entries)
  if (!hits.length) throw Error('Unrecognized game directory')
  const name = handle?.name ?? entries[0].file.webkitRelativePath.split('/')[0]
  for (const g of games) {
    if (handle && g.handle && (await handle.isSameEntry(g.handle))) {
      g.hits = hits
      await state('games', games)
      return draw()
    }
    if (
      !handle &&
      !g.handle &&
      g.name === name &&
      confirm('Reconnect ' + name + '?')
    ) {
      temp.set(g.id, entries)
      g.hits = hits
      await state('games', games)
      return draw()
    }
  }
  const game = { id: crypto.randomUUID(), name, handle, hits }
  games.push(game)
  if (!handle) temp.set(game.id, entries)
  await state('games', games)
  draw()
}
$('folder').onchange = (e) =>
  add(
    null,
    [...e.target.files].map((file) => ({
      file,
      path: file.webkitRelativePath.split('/').slice(1).join('/'),
    })),
  ).catch(report)
async function launch(game) {
  if (!game || playing) return
  playing = true
  let unlock
  try {
    if (
      game.handle &&
      (await game.handle.requestPermission({ mode: 'readwrite' })) !== 'granted'
    )
      throw Error('Directory permission required')
    if (navigator.locks) {
      let acquired
      const locked = new Promise((resolve) => {
        acquired = resolve
      })
      navigator.locks
        .request('shinki:' + game.id, { ifAvailable: true }, (lock) => {
          acquired(!!lock)
          if (lock)
            return new Promise((resolve) => {
              unlock = resolve
            })
        })
        .catch(() => acquired(false))
      if (!(await locked)) throw Error('Game open in another tab')
    }
    const entries = game.handle ? await list(game.handle) : temp.get(game.id)
    if (!entries) throw Error('Select the game folder again')
    game.hits = await recognize(entries)
    const core = choose(game)
    if (!core) throw Error('No compatible core')
    const storage = await mount(game, entries, core.spec.userFiles ?? [])
    await storage.retry()
    const settings = game.settings ?? {}
    const customFont = await state('font:' + game.id)
    const font = customFont ??
      (await (
        await fetch(
          language === 'zh'
            ? 'NotoSansSC-Variable.ttf'
            : 'NotoSansJP-Variable.ttf',
        )
      ).arrayBuffer())
    game.time = Date.now()
    await state('games', games)
    const started = performance.now()
    if(core.spec.media){
      const files=await state('firmware:'+core.spec.plugin_id)??[]
      const known=new Set(entries.map(e=>e.path.toLowerCase()))
      for(const file of files){
        const path=core.spec.media.system+'/'+file.name
        if(!known.has(path.toLowerCase()))entries.push({file,path})
      }
    }
    const auth=captionAuth
    captionAuth=null
    await play(core, entries, storage, font, {...settings,hasCustomFont:!!customFont,auth:auth?.game===game.id?auth:null}, async () => {
      game.duration =
        (game.duration ?? 0) + Math.round(performance.now() - started)
      await state('games', games)
    })
  } catch (e) {
    unlock?.()
    playing = false
    throw e
  }
}
async function options(g) {
  const spec = choose(g)?.spec
  $('core-name').textContent = spec?.display_name ?? g.name
  $('fields').replaceChildren()
  for (const field of spec?.settings ?? []) {
    if (field.type !== 'bool') continue
    const label = document.createElement('label'),
      input = document.createElement('input')
    input.type = 'checkbox'
    input.name = field.id
    input.checked = !!g.settings?.[field.id]
    label.append(input, field.label)
    $('fields').append(label)
  }
  $('media').hidden=!spec?.media
  $('bios').value=''
  if(spec?.media){
    const files=g.handle?await list(g.handle):temp.get(g.id)??[]
    const images=files.map(e=>e.path).filter(p=>!p.includes('/')&&spec.media.extensions.includes(p.split('.').pop().toLowerCase())).sort()
    $('bootdisk').replaceChildren(new Option('Auto',''),...images.map(p=>new Option(p,p)))
    $('bootdisk').value=images.includes(g.settings?.boot)?g.settings.boot:''
  }
  $('subtitles').hidden=!spec?.captions
  for(const id of ['mode','size','color','url','model'])$(id).value=g.settings?.[id]??({mode:'source',size:22,color:'#ffffff'}[id]??'')
  if (spec?.captions) {
    const inherit = $('inherit-caption')
    const custom = !!(await state('font:' + g.id))
    inherit.checked = g.settings?.inheritCaption ??
      (!custom && !['mode','size','color'].some(key => g.settings?.[key] != null))
    inherit.onchange = () => {
      for (const id of ['mode','size','color','font']) $(id).disabled = inherit.checked
    }
    inherit.onchange()
  } else {
    $('font').disabled = false
  }
  $('dict').value=''
  $('online').checked=false
  $('secret').value=''
  $('font').value = ''
  $('export').onclick = async () => {
    const log = (await state('writes:' + g.id)) ?? {}
    const data = []
    for (const [path, record] of Object.entries(log)) {
      const backup = await state('backup:' + g.id + ':' + path)
      if (backup)
        data.push(['backup/' + path, Array.from(new Uint8Array(backup))])
      if (record.bytes) data.push([path, Array.from(record.bytes)])
    }
    const a = document.createElement('a')
    a.download = g.name + '.json'
    a.href = URL.createObjectURL(new Blob([JSON.stringify(data)]))
    a.click()
    setTimeout(() => URL.revokeObjectURL(a.href), 1000)
  }
  $('options').onclose = async () => {
    const previous=g.settings
    g.settings = Object.fromEntries(
      [...$('fields').querySelectorAll('input')].map((input) => [
        input.name,
        input.checked,
      ]),
    )
    if(spec?.media){
      g.settings.boot=$('bootdisk').value
      const bios=Array.from($('bios').files).filter(f=>/\.(rom|bmp|wav)$/i.test(f.name)&&f.size<=4194304)
      if(bios.length)await state('firmware:'+spec.plugin_id,bios)
    }
    if(spec?.captions){
      for(const id of ['mode','size','color','url','model'])g.settings[id]=$(id).value
      g.settings.inheritCaption = $('inherit-caption').checked
      g.settings.dict=previous?.dict??{}
      if($('dict').files[0]){
        try {
          const table=JSON.parse(await $('dict').files[0].text())
          if(!table||typeof table!=='object'||Array.isArray(table)||Object.values(table).some(t=>typeof t!=='string'))throw Error('Expected a JSON object of strings')
          g.settings.dict=table
        }catch(e){g.settings=previous;$('secret').value='';report(e);return}
      }
      captionAuth={game:g.id,enabled:$('online').checked,key:$('secret').value}
      $('secret').value=''
    }
    if ($('font').files[0])
      await state('font:' + g.id, await $('font').files[0].arrayBuffer())
    await state('games', games)
  }
  $('options').showModal()
}
async function action(type, id) {
  status('')
  const g = games.find((g) => g.id === id),
    s = sources.find((s) => s.id === id)
  switch (type) {
    case 'error':
      return status(id)
    case 'draw':
      return draw()
    case 'captions':
    case 'theme':
    case 'language':
      localStorage[type] = id
      return
    case 'add':
      if (!localStorage.folderNotice) {
        if (
          !confirm(
            warning +
              '\n' +
              (language === 'zh'
                ? '仅选择游戏目录。写入会直接修改本地文件，建议先备份。'
                : 'Choose only the game directory. Back up your saves before granting write access.'),
          )
        )
          return
        localStorage.folderNotice = '1'
      }
      if (!window.showDirectoryPicker) return $('folder').click()
      return add(await showDirectoryPicker({ mode: 'readwrite' }))
    case 'options':
      return options(g)
    case 'play':
      return launch(g)
    case 'remove':
      if (g) {
        games.splice(games.indexOf(g), 1)
        await state('games', games)
      }
      break
    case 'install': {
      const [plugin, origin] = JSON.parse(id)
      return downloadCore(
        sources.find((row) => row.id === origin),
        plugin,
      )
    }
    case 'update':
      for (const [plugin, core] of installed) {
        const src = sources.find((s) => s.id === core.source)
        if (src?.enabled && src.entries?.some((e) => e.plugin_id === plugin))
          await downloadCore(src, plugin)
      }
      return
    case 'cancel':
      download?.abort()
      return
    case 'uninstall':
      installed.delete(id)
      await saveInventory()
      break
    case 'source': {
      const u = new URL(source_url(id))
      if (!sources.some((s) => s.url === u.href))
        sources.push({ id: u.href, url: u.href, name: u.host, enabled: true })
      return refresh()
    }
    case 'forget':
      if (
        s &&
        !s.official &&
        ![...installed.values()].some((core) => core.source === id)
      )
        sources.splice(sources.indexOf(s), 1)
      return refresh()
    case 'enable':
    case 'disable':
      s.enabled = type === 'enable'
      return refresh()
    case 'refresh':
      return refresh()
  }
  draw()
}
globalThis.shinki = (type, id) => action(type, id).catch(report)
await init()
// winit 0.30 unwinds to the browser after registering its event loop.
try {
  boot(
    localStorage.language ??
      (navigator.language.startsWith('zh')
        ? 'zh-CN'
        : navigator.language.split('-')[0]),
    localStorage.theme ?? 'system',
    matchMedia('(prefers-color-scheme: dark)').matches,
    localStorage.captions ?? '',
  )
} catch (error) {
  if (!String(error).includes('Using exceptions for control flow')) throw error
}
status('')
draw()
refresh().catch(report)
