import init, { boot, render } from './pkg/shinki_emu_manager_web.js'
import { official, local, latest, install, compare } from './catalog.js'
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
const temp = new Map()
let query = '',
  sort = 'title',
  selected,
  download,
  playing = false
let core = await state('core')
for (const s of sources) s.phase = ''
if (core) {
  const { sha } = await import('./catalog.js')
  const { binding } = await import('./binding.js')
  if ((await sha(core.glue)) !== binding) core = null
}
function draw() {
  const rows = games.filter((g) =>
    g.name.toLowerCase().includes(query.toLowerCase()),
  )
  rows.sort((a, b) =>
    sort === 'title' ? a.name.localeCompare(b.name) : b.time - a.time,
  )
  render(
    JSON.stringify({
      games: rows,
      selected,
      query,
      sort,
      ready: !!core,
      sources: sources.map((s) => {
        const installed = core?.source === s.id
        const current = installed ? core.entry.version : null
        return {
          ...s,
          installed,
          version: current ?? (s.enabled ? s.entry?.version : null),
          update:
            installed &&
            s.enabled &&
            s.entry &&
            compare(s.entry, core.entry) > 0
              ? s.entry.version
              : '',
        }
      }),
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
          s.entry = await latest(s)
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
async function downloadCore(source) {
  if (download || !source?.entry || !source.enabled)
    throw Error('No available Web core')
  if (
    core &&
    source.id === core.source &&
    compare(source.entry, core.entry) <= 0
  )
    return
  if (
    core &&
    source.id !== core.source &&
    !confirm('Replace ethornell-rs with ' + source.url + '?')
  )
    return
  download = new AbortController()
  source.phase = 'downloading'
  draw()
  try {
    const next = await install(source, source.entry, download.signal)
    download.signal.throwIfAborted()
    await state('core', next)
    core = next
  } finally {
    download = null
    source.phase = ''
    draw()
  }
}
async function add(handle, files) {
  const entries = handle ? await list(handle) : files
  const system = entries.find((e) => e.path.toLowerCase() === 'system.arc')
  const header = system && (await system.file.slice(0, 16).text())
  if (
    !header ||
    !['PackFile', 'BURIKO ARC20'].some((s) => header.startsWith(s))
  )
    throw Error('Choose a BGI game folder with system.arc')
  const name = handle?.name ?? system.file.webkitRelativePath.split('/')[0]
  for (const g of games) {
    if (handle && g.handle && (await handle.isSameEntry(g.handle))) return
    if (
      !handle &&
      !g.handle &&
      g.name === name &&
      confirm('Reconnect ' + name + '?')
    ) {
      temp.set(g.id, entries)
      return
    }
  }
  const game = { id: crypto.randomUUID(), name, handle, time: Date.now() }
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
  if (!core || !game || playing) return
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
    const storage = await mount(game, entries)
    await storage.retry()
    $('gbk').checked = !!game.gbk
    $('silent').checked = !!game.silent
    const font =
      (await state('font:' + game.id)) ??
      (await (
        await fetch(
          game.gbk ? 'NotoSansSC-Variable.ttf' : 'NotoSansJP-Variable.ttf',
        )
      ).arrayBuffer())
    game.time = Date.now()
    await state('games', games)
    await play(core, entries, storage, font)
  } catch (e) {
    unlock?.()
    playing = false
    throw e
  }
}
function options(g) {
  $('gbk').checked = !!g.gbk
  $('silent').checked = !!g.silent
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
    g.gbk = $('gbk').checked
    g.silent = $('silent').checked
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
    case 'theme':
    case 'language':
      localStorage[type] = id
      return
    case 'select':
      selected = g
      break
    case 'sort':
      sort = id
      break
    case 'search':
      query = id
      break
    case 'add':
      if (!window.showDirectoryPicker) return $('folder').click()
      return add(await showDirectoryPicker({ mode: 'readwrite' }))
    case 'options':
      return options(g)
    case 'play':
      return launch(g)
    case 'remove':
      if (g) {
        games.splice(games.indexOf(g), 1)
        selected = null
        await state('games', games)
      }
      break
    case 'install':
      return downloadCore(s)
    case 'update':
      return downloadCore(sources.find((s) => s.id === core?.source))
    case 'cancel':
      download?.abort()
      return
    case 'uninstall':
      await state('core', null)
      core = null
      break
    case 'source': {
      const u = new URL(id)
      if (
        u.protocol !== 'https:' ||
        u.username ||
        u.password ||
        u.hash ||
        u.search
      )
        throw Error('HTTPS source required')
      if (!u.pathname.endsWith('/')) u.pathname += '/'
      if (!sources.some((s) => s.url === u.href))
        sources.push({ id: u.href, url: u.href, name: u.host, enabled: true })
      return refresh()
    }
    case 'forget':
      if (s && !s.official && core?.source !== id)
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
