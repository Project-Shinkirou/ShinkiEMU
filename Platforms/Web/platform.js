// Browser I/O for Manager work requests. The Rust provider builds the URL,
// applies matching policy and validates the response before a store commit.
import {
  work_plan,
  patch_resources,
  work_response,
  catalog,
  load_catalog,
  log_view,
  message,
} from './pkg/shinki_emu_manager_web.js'
import { official, fetchBytes, sha } from './catalog.js'
import { state } from './storage.js'

export const options = (await state('preferences')) ?? {}
export const roots = (await state('roots')) ?? []
export const pending = Object.create(null)
export const network = { syncing: false, syncStatus: '' }
const logs = []
export function trace(level, text, core = '') {
  const levels = ['error', 'warn', 'info', 'debug', 'trace']
  if (levels.indexOf(level) > levels.indexOf(options.level ?? 'info')) return
  logs.push({
    core,
    line: [
      new Date().toLocaleTimeString(),
      level,
      core,
      String(text).slice(0, 400),
    ]
      .filter(Boolean)
      .join(' '),
  })
  if (logs.length > 250) logs.shift()
}
export function exportLogs() {
  const blob = new Blob([logs.map((r) => r.line).join('\n')], {
    type: 'text/plain;charset=utf-8',
  })
  const a = document.createElement('a')
  a.download = 'ShinkiEMU-Web.log'
  a.href = URL.createObjectURL(blob)
  a.click()
  setTimeout(() => URL.revokeObjectURL(a.href), 1000)
}
export function logView(key) {
  const rows = logs.filter((r) => !key || r.core === key)
  log_view(rows.map((r) => r.line).join('\n'), rows.length)
}
export async function rememberRoot(handle) {
  if (!handle) return
  for (const root of roots) if (await root.handle.isSameEntry(handle)) return
  let label = handle.name
  for (let i = 2; roots.some((r) => r.label === label); i++)
    label = handle.name + ' (' + i + ')'
  await state('roots', [...roots, { handle, label }])
  roots.push({ handle, label })
}
export async function restoreCatalog() {
  const saved = await state('catalog')
  if (saved) load_catalog(...saved)
}
export async function syncCatalog(draw) {
  if (network.syncing) return
  network.syncing = true
  draw()
  try {
    const signal = AbortSignal.timeout(30000)
    const bytes = new Uint8Array(
      await fetchBytes(official + 'index.json', null, signal),
    )
    const index = JSON.parse(catalog(bytes))
    const resources = JSON.parse(patch_resources(bytes))
    const data = await Promise.all(
      index.map(
        async (f) =>
          new Uint8Array(await fetchBytes(official + f.path, f, signal)),
      ),
    )
    load_catalog(...data)
    await state('patch-resources', resources)
    await state('catalog', data)
    network.syncStatus = new Date().toLocaleString()
    trace('info', 'Metadata · ' + network.syncStatus)
  } catch (e) {
    network.syncStatus = message(String(e))
    trace('warn', network.syncStatus)
  } finally {
    network.syncing = false
    draw()
  }
}

let tail = Promise.resolve(),
  nextRequest = 0
async function fetchWork(request) {
  const wait = nextRequest - Date.now()
  if (wait > 0) await new Promise((resolve) => setTimeout(resolve, wait))
  nextRequest = Date.now() + request.delay
  const response = await fetch(request.url, {
    ...(request.body
      ? {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify(request.body),
        }
      : {}),
    credentials: 'omit',
    referrerPolicy: 'no-referrer',
    redirect: 'error',
    signal: AbortSignal.timeout(20000),
  })
  if (response.status === 429) {
    nextRequest =
      Date.now() +
      Math.max(60000, (Number(response.headers.get('retry-after')) || 0) * 1000)
    throw Error('SHINKI_EMU_METADATA_RATE_LIMITED')
  }
  if (!response.ok) throw Error('HTTP ' + response.status)
  const reader = response.body.getReader()
  let size = 0
  const chunks = []
  for (;;) {
    const { done, value } = await reader.read()
    if (done) break
    if ((size += value.length) > 2097152) {
      await reader.cancel()
      throw Error('SHINKI_EMU_METADATA_RESPONSE_BOUNDS')
    }
    chunks.push(value)
  }
  nextRequest = Date.now() + request.delay
  return new Uint8Array(await new Blob(chunks).arrayBuffer())
}
globalThis.shinkiFetchWork = async (data) => {
  try {
    return await fetchWork(JSON.parse(data))
  } catch (e) {
    throw String(e)
  }
}
export function workQueue(games, updateGame, draw) {
  const scheduled = new Set()
  function run(id, op, value = '') {
    const ticket = { busy: true, op }
    if (op === 'auto') {
      if (scheduled.has(id) || pending[id]) return
      scheduled.add(id)
    } else pending[id] = ticket
    const perform = async () => {
      const game = games.find((g) => g.id === id)
      if (!game || game.excluded || (pending[id] && pending[id] !== ticket)) {
        if (pending[id] === ticket) delete pending[id]
        return
      }
      try {
        const data = JSON.stringify(game)
        let result = JSON.parse(
          work_plan(data, op, value, options.provider ?? 'auto'),
        )
        if (!result) return
        pending[id] = ticket
        draw()
        if (result.url)
          result = JSON.parse(await work_response(data, JSON.stringify(result)))
        if (pending[id] !== ticket) return
        await updateGame(id, (latest) => {
          if (
            pending[id] !== ticket ||
            latest.excluded ||
            JSON.stringify(latest.metadata) !== JSON.stringify(game.metadata)
          )
            return {}
          return result
        })
        if (pending[id] === ticket) delete pending[id]
        trace('info', 'Metadata · ' + op)
      } catch (e) {
        if (pending[id] === ticket || !pending[id]) {
          pending[id] = { op, error: true, text: message(String(e)) }
          trace('warn', 'Metadata · ' + op + ' · ' + String(e))
        }
      } finally {
        if (op !== 'auto' || !game.metadata?.attempted) draw()
      }
    }
    // Local changes need never wait for a slow network request.
    if (op === 'unlink' || op === 'pin') return perform()
    if (op !== 'auto') draw()
    const task = tail.then(perform)
    tail = task.catch(() => {})
    return task
  }
  const auto = async () => {
    for (const game of games.slice()) {
      if (!game.excluded) await run(game.id, 'auto', game.name)
    }
  }
  return { run, auto }
}

globalThis.shinkiImage = async (key) =>
  key.startsWith('cover:') ? await state(key) : null
export async function coverFile(file) {
  if (!file || file.size > 8388608)
    throw Error('SHINKI_EMU_METADATA_RESPONSE_BOUNDS')
  if (!['image/png', 'image/jpeg', 'image/webp'].includes(file.type))
    throw Error('SHINKI_EMU_METADATA_COVER_BLOCKED')
  const bytes = new Uint8Array(await file.arrayBuffer())
  const key = 'cover:' + (await sha(bytes))
  await state(key, bytes)
  return key
}
export async function localCover(handle, entries, prefix) {
  const names = [
    'cover.jpg',
    'cover.png',
    'cover.webp',
    'cover.jpeg',
    'folder.jpg',
    'folder.png',
  ]
  if (handle) {
    for (const name of names) {
      try {
        return await coverFile(
          await (await handle.getFileHandle(name)).getFile(),
        )
      } catch (e) {
        if (e.name !== 'NotFoundError') trace('warn', 'Cover · ' + e.name)
      }
    }
  } else {
    const row = entries.find(
      (e) =>
        e.path.startsWith(prefix) &&
        names.includes(e.path.slice(prefix.length).toLowerCase()),
    )
    if (row) return coverFile(row.file)
  }
}

// The catalog image hosts permit embedding, but deny cross-origin pixel
// access. Let the browser display those images without reading their bytes.
const layer = document.createElement('div')
layer.id = 'posters'
document.getElementById('canvas').after(layer)
const visible = new Map()
function drop(key) {
  const img = visible.get(key)
  if (!img) return
  visible.delete(key)
  img.onload = img.onerror = null
  img.remove()
  img.removeAttribute('src')
}
let revision = 0,
  cleanup,
  menu
globalThis.shinkiPosterFrame = (serial, reset) => {
  revision = serial
  cancelAnimationFrame(cleanup)
  if (reset) {
    // Navigation can destroy Slint delegates before they report that they
    // left the viewport. Retire the whole old view, including pending loads.
    for (const key of visible.keys()) drop(key)
    menu?.abort()
    layer.hidden = false
    return
  }
  // During a model refresh keep surviving nodes until Slint republishes
  // their geometry, so scrolling and background updates don't flicker.
  cleanup = requestAnimationFrame(() => {
    cleanup = requestAnimationFrame(() => {
      for (const [key, img] of visible) if (img.revision !== revision) drop(key)
    })
  })
}
export function hidePosters() {
  menu?.abort()
  menu = new AbortController()
  const { signal } = menu
  layer.hidden = true
  const show = () => {
    layer.hidden = false
    menu.abort()
  }
  setTimeout(() => {
    if (signal.aborted) return
    window.addEventListener('pointerup', show, { capture: true, signal })
    window.addEventListener('keydown', show, { capture: true, signal })
  }, 100)
}
globalThis.shinkiPoster = (
  id,
  kind,
  url,
  x,
  y,
  width,
  height,
  top,
  bottom,
  serial,
) => {
  if (serial !== revision) return
  const key =
    kind === 'detail' || kind === 'patch-detail' ? kind : kind + ':' + id
  if (!url || width <= 0 || height <= 0 || y + height <= top || y >= bottom) {
    drop(key)
    return
  }
  let img = visible.get(key)
  if (img?.locations !== url) {
    drop(key)
    img = new Image()
    img.dataset.kind = kind
    img.alt = ''
    img.referrerPolicy = 'no-referrer'
    img.decoding = 'async'
    img.onload = () => {
      img.style.visibility = 'visible'
    }
    img.onerror = () => {
      img.style.visibility = 'hidden'
      const next = img.alternatives?.shift()
      if (next) img.src = next
    }
    img.style.position = 'absolute'
    img.style.objectFit = 'cover'
    img.style.borderRadius =
      kind === 'grid' || kind === 'detail' ? '12px' : '4px'
    visible.set(key, img)
    layer.append(img)
    img.locations = url
    img.alternatives = JSON.parse(url)
    img.style.visibility = 'hidden'
    img.src = img.alternatives.shift()
  }
  img.dataset.gameId = id
  img.revision = serial
  Object.assign(img.style, {
    left: x + 'px',
    top: y + 'px',
    width: width + 'px',
    height: height + 'px',
    clipPath:
      'inset(' +
      Math.max(0, top - y) +
      'px 0 ' +
      Math.max(0, y + height - bottom) +
      'px 0)',
  })
}
