// Browser file I/O for the Rust scanner. Only the selected game's
// directory is retained and passed to a running core.
export const isPrivateDirectory = (name) =>
  name.toLowerCase() === '.shinki' ||
  name.toLowerCase().startsWith('.shinki-patch-staging-')

export async function directoryHandle(root, path) {
  for (const name of path.split('/').filter(Boolean)) {
    if (name === '.' || name === '..' || name.includes('\\'))
      throw Error('Invalid path')
    root = await root.getDirectoryHandle(name)
  }
  return root
}

export async function fileIndex(entries, signal) {
  const index = new Map([['', new Map()]])
  for (let i = 0; i < entries.length; i++) {
    if (i % 2048 === 0) {
      await new Promise((resolve) => setTimeout(resolve, 0))
      signal?.throwIfAborted()
    }
    const { path, file } = entries[i]
    const names = path.split('/')
    const leaf = names.pop()
    if (names.some(isPrivateDirectory)) continue
    let parent = ''
    for (const name of names) {
      const key = parent ? parent + '/' + name : name
      if (!index.has(key)) {
        index.get(parent).set(name, null)
        index.set(key, new Map())
      }
      parent = key
    }
    index.get(parent).set(leaf, file)
  }
  return index
}

async function rows(directories, index, path, signal) {
  const key = path.replace(/\/+$/, '')
  if (index) return [...(index.get(key) ?? [])]
  const directory = directories.get(key)
  if (!directory) throw Error('Folder unavailable')
  const result = []
  const batch = []
  for await (const [name, child] of directory.entries()) {
    signal?.throwIfAborted()
    if (child.kind === 'directory') {
      if (isPrivateDirectory(name)) continue
      directories.set(key ? key + '/' + name : name, child)
      result.push([name, null])
    } else {
      batch.push(
        child.getFile().then(
          (file) => result.push([name, file]),
          () => result.push([name, false]),
        ),
      )
      if (batch.length === 24) await Promise.all(batch.splice(0))
    }
  }
  await Promise.all(batch)
  return result
}

export async function inspect({
  handle,
  entries,
  signal,
  progress,
  runtime,
  known = [],
  depth = 5,
  excluded = [],
}) {
  const directories = new Map([['', handle]])
  const index = handle ? null : await fileIndex(entries, signal)
  signal?.throwIfAborted()
  const worker = new Worker('probe.js', { type: 'module' })
  let abort
  try {
    return await new Promise((resolve, reject) => {
      abort = () => reject(signal.reason)
      signal?.addEventListener('abort', abort, { once: true })
      worker.onmessage = async ({ data }) => {
        if (signal?.aborted) return
        if (data.progress) return progress?.(data.progress)
        if (data.directory !== undefined) {
          try {
            const listing = await rows(
              directories,
              index,
              data.directory,
              signal,
            )
            if (!signal?.aborted) worker.postMessage({ rows: listing })
          } catch (error) {
            if (!signal?.aborted) worker.postMessage({ error: String(error) })
          }
        } else if (data.error) reject(Error(data.error))
        else resolve(data.result)
      }
      worker.onerror = (e) => reject(Error(e.message))
      worker.onmessageerror = () =>
        reject(Error('Unreadable directory response'))
      worker.postMessage({ scan: !!progress, runtime, known, depth, excluded })
    })
  } finally {
    worker.terminate()
    signal?.removeEventListener('abort', abort)
  }
}

// Convert provider identities into paths relative to this grant. A matching
// leaf name alone never identifies a game in a different directory.
export async function knownLocations(handle, root, games, signal) {
  const locations = []
  for (const game of games) {
    signal.throwIfAborted()
    if (handle && game.handle) {
      const segments = await handle.resolve(game.handle).catch(() => null)
      if (segments) locations.push([segments.join('/'), game.id])
    } else if (!handle) {
      const path = game.relative ?? game.name
      if (path === root) locations.push(['', game.id])
      else if (path.startsWith(root + '/'))
        locations.push([path.slice(root.length + 1), game.id])
    }
  }
  return locations
}
