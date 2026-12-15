import { binding } from './binding.js'
export const official = 'https://project-shinkirou.github.io/data/shinkiemu/v2/'
export const local = new URL('./v2/', location.href).href
export const sha = async (bytes) =>
  Array.from(
    new Uint8Array(await crypto.subtle.digest('SHA-256', bytes)),
    (b) => b.toString(16).padStart(2, '0'),
  ).join('')
const abi = 'shinki.emu.web.v1'
function check(ok, what) {
  if (!ok) throw Error('Invalid ' + what)
}

async function fetchBytes(url, expected, signal) {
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
const json = (b) => JSON.parse(new TextDecoder().decode(b))
// The release sequence is authoritative for identified forks. Web previews use SemVer.
export function compare(a, b) {
  const sequence =
    (a.identity?.release_sequence || 0) - (b.identity?.release_sequence || 0)
  if (sequence) return sequence
  const [av, ap] = a.version.split('+')[0].split(/-(.*)/)
  const [bv, bp] = b.version.split('+')[0].split(/-(.*)/)
  const cmp = (x, y) => x.localeCompare(y, 'en', { numeric: true })
  return cmp(av, bv) || (ap && bp ? cmp(ap, bp) : Number(!ap) - Number(!bp))
}
export async function latest(source) {
  const index = json(await fetchBytes(source.url + 'index.json'))
  const meta = index.files.find((f) => f.path === 'cores.json')
  check(
    index.schema === 'shinki.emu.metadata.index.v1' && meta?.size <= 8388608,
    'index',
  )
  const catalog = json(await fetchBytes(source.url + 'cores.json', meta))
  check(catalog.schema === 'shinki.emu.core_repository.v2', 'repository')
  return catalog.entries
    .filter(
      (e) =>
        e.platform === 'web-wasm32' &&
        e.abi === abi &&
        e.runtime.target === 'wasm32-unknown-unknown' &&
        e.plugin_id === 'ethornell-rs' &&
        e.runtime.implementations.some(
          (i) => i.family_id === 'ethornell' && i.plugin_id === e.plugin_id,
        ),
    )
    .sort((a, b) => compare(b, a))[0]
}
export async function install(source, entry, signal) {
  const url = new URL(entry.url)
  check(
    !url.username &&
      !url.password &&
      (source.official
        ? url.href.startsWith(
            'https://github.com/Project-Shinkirou/ethornell-rs/releases/download/',
          )
        : url.origin === new URL(source.url).origin),
    'asset origin',
  )
  const bytes = await fetchBytes(url, entry, signal)
  const files = new Map(),
    view = new DataView(bytes)
  let pos = 0
  // Web packages use stored ZIP entries with explicit lengths.
  while (view.getUint32(pos, true) === 0x04034b50) {
    const u16 = (n) => view.getUint16(pos + n, true),
      size = view.getUint32(pos + 18, true)
    check(u16(8) === 0 && !(u16(6) & 9), 'ZIP encoding')
    const name = new TextDecoder().decode(
      bytes.slice(pos + 30, pos + 30 + u16(26)),
    )
    pos += 30 + u16(26) + u16(28)
    check(!files.has(name) && pos + size <= bytes.byteLength, 'ZIP entry')
    files.set(name, bytes.slice(pos, pos + size))
    pos += size
  }
  const m = json(files.get('core.json'))
  check(
    m.schema === 'shinki.emu.core_package.v2' &&
      m.abi === abi &&
      m.plugin_id === entry.plugin_id &&
      m.version === entry.version &&
      m.runtime.target === entry.runtime.target &&
      m.library === 'ethornell_web_bg.wasm',
    'manifest',
  )
  const verified = new Map()
  for (const f of m.files) {
    const data = files.get(f.path)
    check(data && (await sha(data)) === f.sha256, 'file ' + f.path)
    verified.set(f.path, data)
  }
  const wasm = verified.get(m.library),
    glue = verified.get('ethornell_web.js')
  check(
    glue && (await sha(glue)) === binding && WebAssembly.validate(wasm),
    'module',
  )
  return { wasm, glue, entry, source: source.id }
}
