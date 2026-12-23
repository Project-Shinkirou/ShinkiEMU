import {
  validate_save_path,
  needs_save_write,
} from './pkg/shinki_emu_manager_web.js'
import { sha } from './catalog.js'
import { isPrivateDirectory } from './directory.js'
const db = await new Promise((resolve, reject) => {
  const req = indexedDB.open('shinki-web', 1)
  req.onupgradeneeded = () => req.result.createObjectStore('state')
  req.onsuccess = () => resolve(req.result)
  req.onerror = () => reject(req.error)
})
export function state(key, value) {
  return new Promise((resolve, reject) => {
    const tx = db.transaction(
      'state',
      value === undefined ? 'readonly' : 'readwrite',
    )
    const store = tx.objectStore('state')
    const request = value === undefined ? store.get(key) : store.put(value, key)
    tx.oncomplete = () => resolve(request.result)
    tx.onabort = () => reject(tx.error ?? new DOMException('Storage transaction aborted', 'AbortError'))
  })
}
// Read and merge in the same transaction. A tab with a stale library
// snapshot must never overwrite another game's play history or folder grant.
export function editRows(key, edit) {
  return editStores([key], ([rows]) => edit(rows)).then(([rows]) => rows)
}

// Compare and update the effective installation across both profiles atomically.
export function editStores(keys, edit) {
  return new Promise((resolve, reject) => {
    const tx = db.transaction('state', 'readwrite')
    const store = tx.objectStore('state')
    const requests = keys.map(key => store.get(key))
    let rows
    requests.at(-1).onsuccess = () => {
      try {
        rows = requests.map(request => request.result ?? [])
        const changed = edit(rows)
        rows.forEach((value, i) => {
          if (keys.length === 1 || i === changed) store.put(value, keys[i])
        })
      } catch (e) {
        tx.abort()
        reject(e)
      }
    }
    tx.oncomplete = () => resolve(rows)
    tx.onabort = () => reject(tx.error)
  })
}
export async function list(dir, prefix = '') {
  const entries = []
  for await (const [name, h] of dir.entries()) {
    if (h.kind === 'directory' && isPrivateDirectory(name)) continue
    if (h.kind === 'directory')
      entries.push(...(await list(h, prefix + name + '/')))
    else entries.push({ path: prefix + name, file: await h.getFile() })
  }
  return entries
}
export function isUserFile(path, userFiles) {
  const key = path.toLowerCase()
  return userFiles.some((prefix) =>
    prefix.endsWith('/')
      ? key.startsWith(prefix.toLowerCase())
      : key === prefix.toLowerCase(),
  )
}
export async function mount(game, entries, userFiles = []) {
  const key = 'writes:' + game.id
  const log = (await state(key)) ?? {}
  const index = new Map(entries.map((e) => [e.path.toLowerCase(), e]))
  const saves = new Map(),
    bases = new Map()
  // Seed the upstream hosted user tree with its existing aliases and previous writes.
  for (const { path, file } of entries) {
    if (isUserFile(path, userFiles) || Object.hasOwn(log, path)) {
      if (file.size > 64 * 1024 * 1024)
        throw Error('User file exceeds the core limit: ' + path)
      const bytes = new Uint8Array(await file.arrayBuffer())
      saves.set(path, bytes)
      bases.set(path, await sha(bytes))
    }
  }
  for (const [path, record] of Object.entries(log)) {
    if (record.pending) {
      validate_save_path(path)
      if (record.bytes === null) saves.delete(path)
      else saves.set(path, record.bytes)
    }
  }
  // An aborted journal transaction must never reappear in a later write.
  async function journal(path, record) {
    await state(key, { ...log, [path]: record })
    log[path] = record
  }
  async function commit(path, record) {
    if (!game.handle) return
    let dir = game.handle
    const parts = path.split('/'),
      name = parts.pop()
    for (const part of parts)
      dir = await dir.getDirectoryHandle(part, { create: true })
    let file
    try {
      file = await (await dir.getFileHandle(name)).getFile()
    } catch (e) {
      if (e.name !== 'NotFoundError') throw e
    }
    const previous = file ? await file.arrayBuffer() : null
    const current = previous ? await sha(previous) : null
    const desired = record.bytes === null ? null : await sha(record.bytes)
    let write
    try {
      write = needs_save_write(record.base, current, desired)
    } catch (reason) {
      throw Error(String(reason) + ': ' + path)
    }
    if (!write) {
      if (current === null) {
        index.delete(path.toLowerCase())
        bases.delete(path)
      } else {
        index.set(path.toLowerCase(), { path, file })
        bases.set(path, current)
      }
      await journal(path, { pending: false })
      return
    }
    if (previous) await state('backup:' + game.id + ':' + path, previous)
    if (record.bytes === null) {
      if (file) await dir.removeEntry(name)
      index.delete(path.toLowerCase())
      bases.delete(path)
    } else {
      const handle = await dir.getFileHandle(name, { create: true })
      const stream = await handle.createWritable()
      await stream.write(record.bytes)
      await stream.close()
      index.set(path.toLowerCase(), { path, file: await handle.getFile() })
      bases.set(path, desired)
    }
    await journal(path, { pending: false })
  }
  async function persist(path, bytes) {
    validate_save_path(path)
    const old = index.get(path.toLowerCase())
    path = old?.path ?? path
    const record = {
      bytes,
      pending: true,
      base: log[path]?.pending
        ? log[path].base
        : old
          ? (bases.get(path) ?? (await sha(await old.file.arrayBuffer())))
          : null,
    }
    await journal(path, record)
    await commit(path, record)
  }
  return {
    saves: [...saves],
    persist,
    async retry() {
      for (const [path, record] of Object.entries(log))
        if (record.pending) await commit(path, record)
    },
  }
}
