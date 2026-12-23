import init, {
  boot,
  plugin_fields,
  game_failure,
  remember_removed,
  apply_receipt,
  open_game,
  render,
  download_entry,
  subscription,
  identify_archive,
  game_edit,
  activate_input,
  launch_plan,
  message,
  check_ready,
  capture_key,
  menu_pad,
  session_change,
  finish_import,
  import_rows,
  effect_edit,
  batch_event,
  recommended,
} from './pkg/shinki_emu_manager_web.js'
import { official, local, latest, install, sha, unpack } from './catalog.js'
import { bindExtensions } from './extensions.js'
import { state, list, mount, editRows, editStores } from './storage.js'
import { patchIO } from './patch-io.js'
import { readLicense, syncCollection, showFolder } from './services.js'
import { play, readPad, sessionAction, sessionInput } from './player.js'
import {
  options,
  roots,
  pending,
  network,
  trace,
  exportLogs,
  logView,
  rememberRoot,
  restoreCatalog,
  syncCatalog,
  workQueue,
  coverFile,
  localCover,
  hidePosters,
} from './platform.js'
import { runtime } from './startup.js'
import { inspect, directoryHandle, knownLocations } from './directory.js'
const $ = (id) => document.getElementById(id)
const status = (text) => ($('status').textContent = text)
const report = (e) => {
  if (e?.name === 'AbortError') return status('')
  const text = message(String(e))
  trace('error', text)
  status(text)
}
let retryGame
const games = (await state('games')) ?? []
// A legacy player on the same origin can still own the unversioned source list.
const priorKey = local.endsWith('/v3/') ? 'sources-v4-layout2-v3' : 'sources-v4-layout2'
const sourcesKey = priorKey + '-portable-v1'
const cache = await state(sourcesKey)
const savedSources = cache?.sources
const profiles = new Map(cache?.profiles ?? [])
const sources = savedSources ?? [
  {
    id: 'official',
    official: true,
    name: 'ShinkiEMU',
    url: official,
    enabled: true,
  },
  ...(local === official ? [] : [{ id: local, name: 'Web', url: local, enabled: true }]),
]
if (!savedSources) {
  // Retain user subscriptions without importing cached packages, authority or legacy defaults.
  const previous = (await state(priorKey)) ?? (local.endsWith('/v3/')
    ? (await state('sources-v4-layout1-v3')) ?? (await state('sources-v4-layout2')) ?? (await state('sources-v4-layout1'))
    : await state('sources-v4-layout1'))
  if (Array.isArray(previous)) {
    for (const row of previous) {
      if (row?.official || row?.id !== row?.url || typeof row?.url !== 'string') continue
      try {
        const url = new URL(row.url)
        if (url.origin === location.origin || url.origin === new URL(official).origin) {
          if (/^\/shinkiemu\/(play|manager\/[a-f0-9]{40})\/v2\/$/.test(url.pathname) ||
              url.pathname === '/data/shinkiemu/v2/') continue
        }
        const { insert } = JSON.parse(subscription('source', row.url, local, JSON.stringify(sources), '[]'))
        insert.enabled = row.enabled === true && (!local.endsWith('/v3/') || url.pathname.endsWith('/v3/'))
        sources.push(insert)
      } catch {
        // Invalid or duplicate sources remain available to the previous player.
      }
    }
  }
}
async function updateGame(id, patch) {
  const updated = await editRows('games', (rows) => {
    const current = rows.find((row) => row.id === id)
    if (!current) throw Error('SHINKI_EMU_GAME_NOT_FOUND')
    Object.assign(current, patch(current))
  })
  games.splice(0, games.length, ...updated)
}
globalThis.shinkiLocalTime = (ms) => new Date(ms).toLocaleString()
const temp = new Map()
const metadata = workQueue(games, updateGame, draw)
let defaults = '',
  replacement = null,
  batch = null
const diagnostics = Object.create(null)
const gpu = !!(await navigator.gpu?.requestAdapter().catch(() => null))
let lastScan = '',
  scan,
  download,
  playing = false
const stores = ['cores-v4-layout2', 'cores-v4-layout2-portable-v1']
const installed = new Map()
function mergeInventory(groups) {
  installed.clear()
  for (const [i, rows] of groups.entries())
    for (const [key, value] of rows) installed.set(key, { ...value, portable: i === 1 })
}
mergeInventory(await Promise.all(stores.map(async key => (await state(key)) ?? [])))
const inventory = () => Array.from(installed.values(), (c) => c.entry)
async function saveInventory(plugin, core, expected = installed.get(plugin)) {
  const next = await editStores(stores, (groups) => {
    const active = groups[1].some(([id]) => id === plugin) ? 1 : 0
    const stored = groups[active].find(([id]) => id === plugin)?.[1]
    const target = core ? Number(core.portable) : active
    const rows = groups[target]
    const index = rows.findIndex(([id]) => id === plugin)
    if (
      (stored && active !== Number(expected?.portable)) ||
      (core && active === 1 && target === 0) ||
      stored?.entry.sha256 !== expected?.entry.sha256 ||
      stored?.source !== expected?.source
    )
      throw Error('SHINKI_EMU_CORE_INSTALL_REPLACE_REQUIRED')
    if (index >= 0) rows.splice(index, 1)
    if (core) rows.push([plugin, core])
    return target
  })
  mergeInventory(next)
}
const plan = (game) =>
  JSON.parse(
    launch_plan(
      JSON.stringify(game),
      JSON.stringify(inventory()),
      JSON.stringify(options.defaults ?? {}),
    ),
  )
for (const source of sources) delete source.loading
let language = (
  localStorage.language && localStorage.language !== 'system'
    ? localStorage.language
    : navigator.language
).split('-')[0]
bindExtensions(installed, () => language)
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
  zh: '桌面 Chrome / Edge。先在「核心」中安装核心，再从游戏库选择本地游戏目录。静态页面无法接管商店登录、访问物理光驱或启动本地翻译进程。滤镜支持内置 WGSL，暂不支持外部 HLSL。跨域下载需来源允许。联网匹配会发送游戏标题。请只运行可信的 Luau 补丁。原位操作会逐文件写入，断电可能导致中断。备份存档后再授权，使用退出按钮完成写入。',
  ja: 'デスクトップ Chrome / Edge。コアをインストールしてゲームフォルダーを選択してください。ストア認証、光学ドライブ、翻訳プロセスの起動には対応していません。組込 WGSL フィルターを使用できます。外部配布元は CORS 許可が必要です。作品名をオンライン照合します。信頼できる Luau パッチのみ実行してください。停電で書き込みが中断されることがあります。セーブをバックアップし、終了ボタンで保存を完了してください。',
  en: 'Desktop Chrome / Edge. Install a core in Cores, then select your game folder in Library. This player cannot access physical drives, sign into stores or launch local translators. Only built-in WGSL filters are available. Cross-origin downloads require CORS. Online matching sends game titles. Only use trusted Luau patches. Power loss can interrupt in-place writes. Back up saves and use Exit to finish writing.',
}
$('help').onclick = (e) => {
  e.preventDefault()
  alert((guide[language] ?? guide.en) + '\n\n' + warning)
}
$('exit').textContent = { zh: '退出', ja: '終了' }[language] ?? 'Exit'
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
      patch: patch.view(),
      options,
      pending,
      ...network,
      roots: roots.map((r) => r.label),
      gpu,
      defaults,
      replacement: replacement?.info,
      diagnostics,
      scan: scan?.progress,
      lastScan,
      now: Date.now(),
      installed: inventory(),
      specs: Object.fromEntries([...installed].map(([id, c]) => [id, c.spec])),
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
          const [entries, digests] = await latest(s)
          profiles.set(s.id, digests)
          s.entries = entries
          s.status = 'ready'
          s.error = ''
        } catch (e) {
          s.status = 'error'
          s.error = String(e)
        }
      }),
  )
  await state(sourcesKey, { sources, profiles: [...profiles] })
  draw()
}
async function applyPreset(id) {
  await updateGame(id, (game) => {
    const { plugin, package: key } = plan(game)
    return JSON.parse(
      recommended(
        JSON.stringify(game),
        plugin,
        JSON.stringify(installed.get(key).spec),
      ),
    )
  })
  draw()
}
async function runBatch(targets) {
  if (batch || download || !targets.length) return
  batch = { cancelled: false }
  batch_event('start', JSON.stringify(targets))
  try {
    for (const [plugin, origin] of targets) {
      let result = 'cancel'
      try {
        if (!batch.cancelled && installed.get(plugin)?.source === origin) {
          result = (await downloadCore(
            sources.find((s) => s.id === origin),
            plugin,
          ))
            ? 'success'
            : 'cancel'
        }
      } catch (e) {
        if (e.name !== 'AbortError') {
          result = 'error'
          trace('error', e, plugin)
        }
      }
      batch_event(result, plugin)
      draw()
    }
  } finally {
    batch = null
    draw()
  }
}
async function requirePortable() {
  let context
  try {
    context = new AudioContext({ sampleRate: 48000 })
    if (context.sampleRate === 48000 && context.audioWorklet &&
        globalThis.AudioWorkletNode && globalThis.MessageChannel && globalThis.indexedDB) {
      await context.audioWorklet.addModule('audio-worklet.js')
      return
    }
  } catch {
    // The host cannot provide consumed-frame receipts.
  } finally {
    await context?.close()
  }
  throw Error(({ zh: '此核心需要 48 kHz AudioWorklet 和存档提交服务。',
    ja: 'このコアには 48 kHz AudioWorklet と保存確定サービスが必要です。' })[language]
    ?? 'This core requires 48 kHz AudioWorklet and file commit support.')
}
async function downloadCore(source, plugin, archive, consent) {
  if (download || !source?.enabled) return
  const core = installed.get(plugin)
  const raw = download_entry(
    plugin,
    JSON.stringify(source.entries ?? []),
    JSON.stringify(core?.entry ?? null),
    core?.source === source.id,
  )
  if (!raw) return
  const { entry, replace } = JSON.parse(raw)
  const digests = profiles.get(source.id)
  if (!Array.isArray(digests)) throw Error('Missing host profile. Refresh the catalog.')
  const portable = digests.includes(entry.sha256)
  if (core?.portable && !portable)
    throw Error('Uninstall the portable version before reverting to the legacy version.')
  if (consent && (!replace || consent.origin !== core?.source))
    throw Error('SHINKI_EMU_CORE_INSTALL_REPLACE_REQUIRED')
  if (replace) {
    if (!consent) {
      replacement = {
        info: { id: plugin, origin: source.id, version: entry.version },
        sha: entry.sha256,
        previous: core.entry.sha256,
        origin: core.source,
        archive,
      }
      draw()
      return
    }
    if (entry.sha256 !== consent.sha || core.entry.sha256 !== consent.previous)
      throw Error('SHINKI_EMU_CORE_INSTALL_REPLACE_REQUIRED')
  }
  if (
    !consent &&
    !confirm(
      warning + '\n\n' + plugin + ' • ' + entry.version + '\n' + source.url,
    )
  )
    return
  download = new AbortController()
  source.loading = plugin
  draw()
  try {
    if (portable) await requirePortable()
    const next = archive
      ? unpack(source.id, entry, archive)
      : await install(source, entry, download.signal)
    download.signal.throwIfAborted()
    if (!source.enabled || !sources.includes(source)) return
    await saveInventory(plugin, { ...next, portable }, core)
    trace('info', 'CoreKit · ' + entry.version, plugin)
    return true
  } finally {
    download = null
    delete source.loading
    draw()
  }
}
async function add(handle, files) {
  if (scan || playing || patch.busy()) return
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
      known: await knownLocations(
        handle,
        root,
        games.filter((g) => !g.excluded),
        signal,
      ),
      excluded: (
        await knownLocations(
          handle,
          root,
          games.filter((g) => g.excluded),
          signal,
        )
      ).map(([path]) => path),
      depth: options.depth ?? 5,
      runtime,
      handle,
      entries,
      signal,
      progress(value) {
        scan.progress = value
        draw()
      },
    })
    const next = new Map()
    const links = new Map()
    const records = []
    let reconnect
    const patches = JSON.parse(
      import_rows(root, Date.now(), JSON.stringify(result.games)),
    )
    for (const { path, ...patch } of patches) {
      signal.throwIfAborted()
      const id = patch.id
      if (handle) {
        try {
          patch.handle = await directoryHandle(handle, path)
        } catch {
          result.errors++
          continue
        }
      } else {
        const previous = games.find((g) => g.id === id)
        if (previous?.handle) continue
        if (previous && !temp.has(id)) {
          reconnect ??= confirm('Reconnect ' + root + '?')
          if (!reconnect) continue
        }
        links.set(id, { entries, prefix: path ? path + '/' : '' })
      }
      if (!games.find((g) => g.id === id)?.customCover) {
        const cover = await localCover(
          patch.handle,
          entries,
          path ? path + '/' : '',
        )
        if (cover) patch.cover = cover
      }
      next.set(id, patch)
    }
    signal.throwIfAborted()
    scan.controller = null
    await rememberRoot(handle)
    if (result.games.length) {
      scan.controller = null
      const updated = await editRows('games', (rows) => {
        for (const patch of next.values()) {
          const existing = rows.find((g) => g.id === patch.id)
          if (existing?.handle && !patch.handle) continue
          if (patch.hits.length) records.push([patch.id, !existing])
          if (existing) {
            Object.assign(existing, patch, {
              added: existing.added ?? patch.added,
            })
          } else rows.push(patch)
        }
      })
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
    trace('info', lastScan)
    status(lastScan)
    metadata.auto().catch(report)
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
async function gameEntries(game) {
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
  return entries
}
function applyProfile(game, profile) {
  return JSON.parse(
    apply_receipt(
      JSON.stringify(game),
      JSON.stringify(profile),
      JSON.stringify(inventory()),
      JSON.stringify(installed.get(profile.plugin_id)?.spec ?? {}),
    ),
  )
}
const patch = patchIO({
  validate: applyProfile,
  games,
  inventory,
  draw,
  entries: gameEntries,
  coreFor(game) {
    try {
      return installed.get(plan(game).package)
    } catch {
      return null
    }
  },
  async open(handle, lastProfile, inPlace) {
    await add(handle)
    const row = await Promise.all(
      games.map(async (g) =>
        g.handle && (await g.handle.isSameEntry(handle)) ? g : null,
      ),
    )
    const game = row.find(Boolean)
    if (!game) throw Error('SHINKI_EMU_FAMILY_PROBE_REQUIRED')
    if (lastProfile && !inPlace) {
      applyProfile(game, lastProfile)
      await updateGame(game.id, () => ({ patchProfile: lastProfile }))
    }
    open_game(game.id)
    draw()
  },
})
async function launch(game) {
  check_ready(playing, !!scan || !!download, patch.busy())
  if (!game) throw Error('SHINKI_EMU_GAME_NOT_FOUND')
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
    const patchRef = await state('patch-backup:' + game.id)
    if (patchRef?.pending)
      throw Error('Interrupted patch. Restore the backup first.')
    const entries = await gameEntries(game)
    const hits = await inspect({ entries, runtime })
    const profile = patchRef?.profile ?? game.patchProfile
    const source = { ...game, hits }
    const overrides = profile ? applyProfile(source, profile) : {}
    const launch = plan({ ...source, ...overrides })
    const core = installed.get(launch.package)
    const storage = await mount(game, entries, core.spec.userFiles ?? [])
    await storage.retry()
    activate_input(JSON.stringify(game), JSON.stringify(launch.render))
    const settings = launch.settings
    const preferred = overrides.patchFont
    const patchFont =
      preferred && entries.find((e) => e.path === preferred)?.file
    if (preferred && !patchFont) throw Error('Patch font unavailable')
    const font =
      (await state('font:' + game.id)) ??
      (await patchFont?.arrayBuffer()) ??
      (await state('default-font:' + launch.plugin)) ??
      (await (
        await fetch(
          language === 'zh'
            ? 'NotoSansSC-Variable.ttf'
            : 'NotoSansJP-Variable.ttf',
        )
      ).arrayBuffer())
    const session = crypto.randomUUID()
    await play(core, entries, storage, font, settings, async (event) => {
      await updateGame(game.id, (current) => ({
        hits,
        ...JSON.parse(
          session_change(
            JSON.stringify(current),
            session,
            Date.now(),
            event,
            JSON.stringify(launch),
          ),
        ),
      }))
    })
  } finally {
    unlock?.()
    playing = false
    draw()
  }
}
async function exportSaves(g) {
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
async function action(type, id) {
  if (
    type === 'game-input' ||
    type === 'pointer-region' ||
    type === 'engine-action' ||
    type === 'modal'
  )
    return sessionInput(type, id)
  if (type === 'session') return sessionAction(id)
  if (type === 'hide-posters') return hidePosters()
  if (type !== 'draw') status('')
  const g = games.find((g) => g.id === id),
    s = sources.find((s) => s.id === id)
  switch (type) {
    case 'error':
      return status(message(id))
    case 'draw':
      return draw()
    case 'appearance': {
      const a = JSON.parse(id)
      localStorage.appearance = id
      localStorage.theme = a.theme_mode
      localStorage.language = a.language
      language = (
        a.language === 'system' ? navigator.language : a.language
      ).split('-')[0]
      updateTheme()
      return
    }
    case 'extension-setting': {
      const [key,value,reset]=JSON.parse(id)
      const storage='luau-extensions-v1'
      if(!key)plugin_fields(JSON.stringify(await state(storage)??[]),'','',false)
      else await editRows(storage, entries=>{
        const cfg=plugin_fields(JSON.stringify(entries),key,value,reset)
        entries.find(e=>e.id===key.split('/')[0]).configuration=JSON.parse(cfg)
      })
      return
    }
    case 'mapping':
      localStorage.mapping = id
      return
    case 'binding':
    case 'game-edit': {
      const [gameId, value] = JSON.parse(id)
      const change = type === 'binding' ? ['plugin', value] : value
      await updateGame(gameId, (current) => {
        return JSON.parse(
          game_edit(
            JSON.stringify(current),
            JSON.stringify(change),
            JSON.stringify(inventory()),
          ),
        )
      })
      break
    }
    case 'effect': {
      const effects = JSON.parse(
        effect_edit(JSON.stringify(options.effects ?? {}), id, gpu),
      )
      await state('preferences', { ...options, effects })
      options.effects = effects
      sessionAction('filters')
      break
    }
    case 'license':
      return readLicense(id)
    case 'export-logs':
      return exportLogs()
    case 'folder-view':
      return showFolder(g?.handle, temp.get(id))
    case 'collection': {
      const [gameId, ...progress] = JSON.parse(id)
      return syncCollection(
        games.find((row) => row.id === gameId),
        progress,
      )
    }
    case 'update-settings':
      localStorage.managerUpdate = id
      return
    case 'release-url':
      window.open(id, '_blank', 'noopener,noreferrer')
      return
    case 'prepare-config':
      plan(g)
      break
    case 'default-path': {
      const [plugin, key] = JSON.parse(id)
      if (key !== 'host.font') throw Error('SHINKI_EMU_CONFIG_FIELD_UNKNOWN')
      $('font').value = ''
      $('font').onchange = async () => {
        try {
          const file = $('font').files[0]
          if (file) {
            await state('default-font:' + plugin, await file.arrayBuffer())
            await action(
              'preference',
              JSON.stringify([
                'fonts',
                { ...options.fonts, [plugin]: file.name },
              ]),
            )
          }
        } catch (error) {
          report(error)
        }
      }
      return $('font').click()
    }
    case 'patch': {
      if (playing || scan || download)
        throw Error('SHINKI_EMU_FAMILY_SESSION_ALREADY_ACTIVE')
      return patch.action(...JSON.parse(id))
    }
    case 'logs':
      return logView(id)
    case 'reload':
      return location.reload()
    case 'open-path':
      if (id === 'third-party-notices')
        window.open(
          new URL('./THIRD_PARTY_NOTICES.md', location.href).href,
          '_blank',
          'noopener,noreferrer',
        )
      return
    case 'sync':
      return Promise.all([syncCatalog(draw), refresh()])
    case 'metadata': {
      const [gameId, op, value] = JSON.parse(id)
      if (op === 'preset') return applyPreset(gameId)
      return metadata.run(gameId, op, value)
    }
    case 'preference': {
      const [key, value] = JSON.parse(id)
      await state('preferences', { ...options, [key]: value })
      options[key] = value
      if (key === 'scaling' || key === 'fps') sessionAction('filters')
      break
    }
    case 'remove-root': {
      const next = roots.filter((r) => r.label !== id)
      await state('roots', next)
      roots.splice(0, roots.length, ...next)
      break
    }
    case 'rescan': {
      if (scan || playing) return
      for (const { handle } of roots.slice()) {
        if ((await handle.requestPermission({ mode: 'read' })) !== 'granted')
          throw Error('Directory permission required')
        await add(handle)
      }
      return
    }
    case 'cover':
      $('cover').value = ''
      $('cover').onchange = async () => {
        try {
          const cover = await coverFile($('cover').files[0])
          await updateGame(id, () => ({ cover, customCover: true }))
          draw()
        } catch (e) {
          report(e)
        }
      }
      return $('cover').click()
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
                ? '可以选择单款游戏或整个游戏库。将记住库目录并联网匹配游戏标题。扫描只读，启动时再授权游戏目录写入。'
                : 'Choose a game or library folder. The library folder is remembered and titles are matched online. Scanning is read-only. Grant write access to the game when playing.'),
          )
        )
          return
        localStorage.folderNotice = '1'
      }
      if (!window.showDirectoryPicker) return $('folder').click()
      return add(await showDirectoryPicker({ mode: 'read' }))
    case 'export':
      return exportSaves(g)
    case 'font':
      $('font').value = ''
      $('font').onchange = async () => {
        try {
          const file = $('font').files[0]
          if (file) await state('font:' + id, await file.arrayBuffer())
        } catch (e) {
          report(e)
        }
      }
      return $('font').click()
    case 'retry-game': {
      game_failure('')
      if (retryGame) return action('play', retryGame)
      return
    }
    case 'play': {
      try {
        await launch(g)
        retryGame = null
      } catch (error) {
        if (error?.name === 'AbortError') return
        retryGame = id
        trace('error', String(error))
        game_failure(String(error))
      }
      return
    }
    case 'remove':
    case 'restore':
      if (g) {
        await updateGame(id, () => ({ excluded: type === 'remove' }))
        if (type === 'remove')
          remember_removed(id, g.metadata?.record?.title ?? g.name)
        else remember_removed('', '')
      }
      break
    case 'forget-game':
      if (g?.excluded) {
        const updated = await editRows('games', (rows) => {
          const index = rows.findIndex((row) => row.id === id)
          if (index >= 0 && rows[index].excluded) rows.splice(index, 1)
        })
        games.splice(0, games.length, ...updated)
        temp.delete(g.id)
      }
      break
    case 'package':
      $('package').value = ''
      $('package').onchange = async () => {
        try {
          const file = $('package').files[0]
          if (!file) return
          if (file.size > 536870912) throw Error('Oversized package')
          const bytes = await file.arrayBuffer()
          const [origin, entry] = JSON.parse(
            identify_archive(
              JSON.stringify(sources),
              file.size,
              await sha(bytes),
            ),
          )
          await downloadCore(
            sources.find((s) => s.id === origin),
            entry.plugin_id,
            bytes,
          )
        } catch (e) {
          report(e)
        }
      }
      return $('package').click()
    case 'install': {
      const [plugin, origin] = JSON.parse(id)
      return downloadCore(
        sources.find((row) => row.id === origin),
        plugin,
      )
    }
    case 'update':
      return runBatch(JSON.parse(id))
    case 'retry-batch':
      return runBatch(JSON.parse(batch_event('retry', '')))
    case 'dismiss-batch':
      batch_event('dismiss', '')
      break
    case 'cancel-batch':
      if (batch) {
        batch.cancelled = true
        download?.abort()
      }
      return
    case 'cancel-replace':
      replacement = null
      break
    case 'confirm-replace': {
      const accepted = replacement
      replacement = null
      draw()
      if (!accepted) return
      return downloadCore(
        sources.find((s) => s.id === accepted.info.origin),
        accepted.info.id,
        accepted.archive,
        accepted,
      )
    }
    case 'diagnose': {
      const core = installed.get(id)
      if (!core) throw Error('SHINKI_EMU_CORE_MISSING')
      const wasm = await WebAssembly.compile(core.wasm)
      if (
        !WebAssembly.Module.exports(wasm).some(
          (e) => e.kind === 'function' && e.name === 'shinki_emu_query',
        )
      )
        throw Error('SHINKI_EMU_CORE_ABI_MISMATCH')
      diagnostics[id] =
        core.entry.abi + ' · ' + core.wasm.length + ' B · shinki_emu_query ✓'
      trace('info', diagnostics[id], id)
      status(diagnostics[id])
      break
    }
    case 'defaults':
      defaults = id
      break
    case 'default-render':
    case 'default-field': {
      if (!defaults) return
      const [key, value, height] = JSON.parse(id)
      if (type === 'default-field' && key === 'host.font' && value === null) {
        await state('default-font:' + defaults, null)
        return action(
          'preference',
          JSON.stringify(['fonts', { ...options.fonts, [defaults]: null }]),
        )
      }
      const change =
        type === 'default-render'
          ? ['render', key, value, height]
          : [value === null ? 'reset' : 'field', key, value]
      const current = options.defaults?.[defaults] ?? {}
      const patch = JSON.parse(
        game_edit(JSON.stringify(current), JSON.stringify(change), '[]'),
      )
      return action(
        'preference',
        JSON.stringify([
          'defaults',
          { ...options.defaults, [defaults]: { ...current, ...patch } },
        ]),
      )
    }
    case 'cancel':
      download?.abort()
      return
    case 'uninstall':
      await saveInventory(id)
      break
    case 'source':
    case 'forget':
    case 'enable':
    case 'disable': {
      const patch = JSON.parse(
        subscription(
          type,
          id,
          local,
          JSON.stringify(sources),
          JSON.stringify([...installed.values()].map((c) => c.source)),
        ),
      )
      if (patch.insert) sources.push(patch.insert)
      else if (patch.remove) sources.splice(sources.indexOf(s), 1)
      else Object.assign(s, patch)
      return refresh()
    }
    case 'refresh':
      return refresh()
  }
  draw()
}
globalThis.shinki = (type, id) => action(type, id).catch(report)
await init()
// A tab with a live session owns the lease. Only recover orphaned journals.
if (navigator.locks) {
  for (const game of games.filter((g) =>
    g.history?.some((s) => s.end_unix_ms == null),
  )) {
    await navigator.locks
      .request('shinki:' + game.id, { ifAvailable: true }, async (lock) => {
        if (lock)
          await updateGame(game.id, (current) =>
            JSON.parse(
              session_change(
                JSON.stringify(current),
                '',
                Date.now(),
                'recover',
                '{}',
              ),
            ),
          )
      })
      .catch(report)
  }
}
// winit 0.30 unwinds to the browser after registering its event loop.
try {
  boot(
    localStorage.language ??
      (navigator.language.startsWith('zh')
        ? 'zh-CN'
        : navigator.language.split('-')[0]),
    localStorage.theme ?? 'system',
    matchMedia('(prefers-color-scheme: dark)').matches,
    localStorage.appearance ?? '',
    localStorage.mapping ?? '',
  )
} catch (error) {
  if (!String(error).includes('Using exceptions for control flow')) throw error
}
window.addEventListener(
  'keydown',
  (e) => {
    if (playing) return
    const key = e.code
      .replace(/^Key/, '')
      .replace(/([a-z])([A-Z])/g, '$1_$2')
      .toLowerCase()
    if (capture_key(key)) {
      e.preventDefault()
      e.stopImmediatePropagation()
    }
  },
  true,
)
let previousButtons = 0
function menuInput() {
  requestAnimationFrame(menuInput)
  if (playing && !document.body.classList.contains('menu-open')) return
  const { buttons } = readPad()
  if (buttons !== previousButtons) {
    previousButtons = buttons
    menu_pad(buttons)
  }
}
menuInput()
status('')
draw()
refresh().catch(report)
restoreCatalog()
  .catch(report)
  .finally(() => syncCatalog(draw))
  .catch(report)
metadata.auto().catch(report)
