import init, {
  boot,
  render,
  download_entry,
  source_url,
  resolve_core,
  finish_import,
} from './pkg/shinki_emu_manager_web.js'
import { official, local, latest, install } from './catalog.js'
import { state, list, mount } from './storage.js'
import { play } from './player.js'
import { runtime } from './startup.js'
import { inspect, directoryHandle, knownLocations } from './directory.js'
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
let lastScan = '',
  scan,
  download,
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
const readOnlyLabel = {
  zh: '只读导入',
  ja: '読み取り専用',
  en: 'Read-only import',
}
const readOnlyHint = {
  zh: '选择游戏或游戏库文件夹。浏览器会先列出所有文件，大目录可能需要几分钟。存档保存在浏览器中。重新打开时需再次选择目录。',
  ja: 'フォルダー全体の列挙に時間がかかることがあります。セーブはブラウザーに保存され、次回はフォルダーを再選択します。',
  en: 'Choose a game or library folder. Listing large folders can take minutes. Saves stay in the browser. Reselect the folder after reopening.',
}
$('readonly').textContent = readOnlyLabel[language] ?? readOnlyLabel.en
$('readonly').onclick = () => {
  if (scan || playing) return
  if (confirm((readOnlyHint[language] ?? readOnlyHint.en) + '\n\n' + warning)) {
    status(
      language === 'zh' ? '正在等待浏览器列出文件…' : 'Waiting for file list…',
    )
    $('folder').click()
  }
}
$('folder').oncancel = () => status('')
const guide = {
  zh: '实验版 · 桌面 Chrome / Edge。先在「核心」中安装核心，再从游戏库选择本地游戏目录。商店、补丁、翻译及滤镜尚未接入。备份存档后再授权，使用退出按钮完成写入。',
  ja: '実験版 · デスクトップ Chrome / Edge。コアをインストールしてゲームフォルダーを選択してください。ストア、パッチ、翻訳、フィルターは未対応です。セーブをバックアップし、終了ボタンで保存を完了してください。',
  en: 'Experimental · Desktop Chrome / Edge. Install a core in Cores, then select your game folder in Library. Store, patches, translation and filters are unavailable. Back up saves and use Exit to finish writing.',
}
$('help').onclick = (e) => {
  e.preventDefault()
  alert((guide[language] ?? guide.en) + '\n\n' + warning)
}
$('exit').textContent = { zh: '退出', ja: '終了' }[language] ?? 'Exit'
$('export').textContent =
  { zh: '导出存档', ja: 'セーブを書き出す' }[language] ?? 'Export saves'
function updateTheme() {
  const setting = localStorage.theme
  document.documentElement.toggleAttribute(
    'data-dark',
    setting === 'dark' ||
      ((!setting || setting === 'system') &&
        matchMedia('(prefers-color-scheme: dark)').matches),
  )
}
updateTheme()
matchMedia('(prefers-color-scheme: dark)').addEventListener(
  'change',
  updateTheme,
)
function draw() {
  render(
    JSON.stringify({
      games,
      scan: scan?.progress,
      lastScan,
      now: Date.now(),
      installed: inventory(),
      origins: Object.fromEntries(
        [...installed].map(([k, c]) => [k, c.source]),
      ),
      sources,
    }),
  )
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
  if (download || !source?.enabled) return
  const core = installed.get(plugin)
  const raw = download_entry(
    plugin,
    JSON.stringify(source.entries ?? []),
    JSON.stringify(core?.source === source.id ? core.entry : null),
  )
  if (!raw) return
  const entry = JSON.parse(raw)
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
async function add(handle, files) {
  if (scan || playing) return
  status('')
  const controller = new AbortController()
  const { signal } = controller
  scan = { controller, progress: { checked: 0, found: 0 } }
  draw()
  try {
    const root = handle?.name ?? files?.[0]?.webkitRelativePath.split('/')[0]
    if (root === undefined) return
    const entries = files?.map((file) => ({
      file,
      path: file.webkitRelativePath.split('/').slice(1).join('/'),
    }))
    const result = await inspect({
      known: await knownLocations(handle, root, games, signal),
      runtime,
      handle,
      entries,
      signal,
      progress(value) {
        scan.progress = value
        draw()
      },
    })
    const next = new Map(games.map((game) => [game.id, game]))
    const links = new Map()
    const records = []
    let reconnect
    for (const { path, hits, ids } of result.games) {
      signal.throwIfAborted()
      const name = path ? path.split('/').pop() : root
      const relative = path ? root + '/' + path : root
      let child = null
      if (handle) {
        try {
          child = await directoryHandle(handle, path)
        } catch {
          result.errors++
          continue
        }
      }
      for (const id of ids.length ? ids : [crypto.randomUUID()]) {
        const existing = next.get(id)
        // A read-only rescan may find additional games hidden by the directory
        // provider. Do not replace a previously granted handle by name.
        if (existing?.handle && !child) continue
        if (existing && !child && !temp.has(id)) {
          reconnect ??= confirm('Reconnect ' + root + '?')
          if (!reconnect) continue
        }
        next.set(id, {
          added: Date.now(),
          ...existing,
          id,
          name,
          relative,
          handle: child,
          hits,
        })
        if (!child) links.set(id, { entries, prefix: path ? path + '/' : '' })
        if (hits.length) records.push([id, !existing])
      }
    }
    signal.throwIfAborted()
    if (result.games.length) {
      scan.controller = null
      const updated = [...next.values()]
      await state('games', updated)
      games.splice(0, games.length, ...updated)
      for (const [id, link] of links) temp.set(id, link)
    }
    lastScan = finish_import(
      JSON.stringify(records),
      result.games.filter((g) => g.hits.length).length,
      result.skipped,
      result.errors,
      result.limited,
    )
    status(lastScan)
  } finally {
    scan = null
    draw()
  }
}
$('folder').onchange = (e) => {
  const files = Array.from(e.target.files)
  e.target.value = ''
  if (files.length) add(null, files).catch(report)
}
async function launch(game) {
  if (!game || playing || scan) return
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
    const link = temp.get(game.id)
    const entries = game.handle
      ? await list(game.handle)
      : link?.entries
          .filter((e) => e.path.startsWith(link.prefix))
          .map((e) => ({
            file: e.file,
            path: e.path.slice(link.prefix.length),
          }))
    if (!entries) throw Error('Select the game folder again')
    game.hits = await inspect({ entries, runtime })
    const core = choose(game)
    if (!core) throw Error('No compatible core')
    const storage = await mount(game, entries, core.spec.userFiles ?? [])
    await storage.retry()
    const settings = game.settings ?? {}
    const font =
      (await state('font:' + game.id)) ??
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
    await play(core, entries, storage, font, settings, async () => {
      game.sessions = (game.sessions ?? 0) + 1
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
function options(g) {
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
    g.settings = Object.fromEntries(
      [...$('fields').querySelectorAll('input')].map((input) => [
        input.name,
        input.checked,
      ]),
    )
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
    case 'theme':
    case 'language':
      localStorage[type] = id
      if (type === 'theme') updateTheme()
      return
    case 'cancel-scan':
      scan?.controller?.abort()
      return
    case 'add':
      if (!localStorage.folderNotice) {
        if (
          !confirm(
            warning +
              '\n' +
              (language === 'zh'
                ? '可以选择单款游戏或整个游戏库。扫描只读，启动时再授权游戏目录写入。'
                : 'Choose a game or library folder. Scanning is read-only. Grant write access to the game when playing.'),
          )
        )
          return
        localStorage.folderNotice = '1'
      }
      if (!window.showDirectoryPicker) return $('folder').click()
      return add(await showDirectoryPicker({ mode: 'read' }))
    case 'options':
      return options(g)
    case 'play':
      return launch(g)
    case 'remove':
      if (g) {
        games.splice(games.indexOf(g), 1)
        temp.delete(g.id)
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
      const u = new URL(
        source_url(
          id,
          JSON.stringify(
            sources
              .filter((s) => !s.official && s.id !== local)
              .map((s) => s.url),
          ),
        ),
      )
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
  )
} catch (error) {
  if (!String(error).includes('Using exceptions for control flow')) throw error
}
status('')
draw()
refresh().catch(report)
