import { checkThreadHost } from './core-loader.js'
import {
  Package,
  repository_profiles,
  repository_index,
} from './pkg/shinki_emu_manager_web.js'
export const official = 'https://project-shinkirou.github.io/data/shinkiemu/v3/'
export const local = new URL(
  location.pathname.startsWith('/shinkiemu/manager/') ? '/data/shinkiemu/v3/' : './v2/',
  location.href,
).href
export const sha = async (bytes) =>
  Array.from(
    new Uint8Array(await crypto.subtle.digest('SHA-256', bytes)),
    (b) => b.toString(16).padStart(2, '0'),
  ).join('')

function check(ok, what) {
  if (!ok) throw Error('Invalid ' + what)
}

export async function fetchBytes(url, expected, signal) {
  const response = await fetch(url, {
    credentials: 'omit',
    redirect: 'error',
    signal,
  })
  if (!response.ok) throw Error(response.status + ' ' + url)
  const limit = expected?.size ?? 8388608
  check(Number.isSafeInteger(limit) && limit > 0 && limit <= 536870912, 'size')
  const reader = response.body.getReader(),
    chunks = []
  let total = 0
  while (true) {
    const { done, value } = await reader.read()
    if (done) break
    if ((total += value.length) > limit) {
      await reader.cancel()
      throw Error('Oversized download')
    }
    chunks.push(value)
  }
  const bytes = await new Blob(chunks).arrayBuffer()
  if (expected)
    check(total === limit && (await sha(bytes)) === expected.sha256, 'SHA-256')
  return bytes
}

export async function latest(source) {
  const meta = JSON.parse(
    repository_index(
      new Uint8Array(await fetchBytes(source.url + 'index.json')),
    ),
  )
  const data = new Uint8Array(await fetchBytes(source.url + 'cores.json', meta))
  if (source.url === official || (source.url === local && local.endsWith('/v3/'))) {
    check(JSON.parse(new TextDecoder().decode(data)).schema === 'shinki.emu.core_repository.v3', 'v3 repository')
  }
  return JSON.parse(repository_profiles(data))
}
export async function install(source, entry, signal) {
  const url = new URL(entry.url)
  check(
    !url.username &&
      !url.password &&
      (source.official
        ? url.href.startsWith(
            entry.repo + '/releases/download/' + entry.release_tag + '/',
          )
        : url.origin === new URL(source.url).origin),
    'asset origin',
  )
  const asset = source.official && source.url === official
    ? new URL('assets/' + entry.sha256 + '.zip', official)
    : url
  const bytes = await fetchBytes(asset, entry, signal)
  return unpack(source.id, entry, bytes)
}
export function unpack(origin, entry, bytes) {
  const archive = new Package(new Uint8Array(bytes), JSON.stringify(entry))
  let wasm, glue, adapter, spec
  const bundled = Object.create(null)
  try {
    wasm = archive.take('shinki_emu_core.wasm')
    glue = archive.take('bindings.js')
    adapter = archive.take('adapter.js')
    spec = JSON.parse(new TextDecoder().decode(archive.take('web.json')))
    for (const id of spec.extensions ?? []) {
      check(typeof id === 'string' && /^[a-zA-Z0-9_-]{1,128}$/.test(id) && !Object.hasOwn(bundled,id), 'extension')
      bundled[id] = archive.take('extensions/' + id + '.zip')
    }
  } finally {
    archive.free()
  }
  check(
    glue && spec.abi_layout === '53484b4900040002' &&
      spec.plugin_id === entry.plugin_id && spec.version === entry.version &&
      (spec.target ?? "wasm32-unknown-unknown") === entry.runtime.target && WebAssembly.validate(wasm),
    'module',
  )
  checkThreadHost(spec)
  return { wasm, glue, adapter, spec, entry, source: origin, bundled }
}
