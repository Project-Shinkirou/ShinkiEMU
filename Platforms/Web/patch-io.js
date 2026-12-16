// Browser file service for the native patch VM. No handles enter the recipe
// worker. Its output is untrusted until the receipt and all hashes are checked.
import { state, list, isUserFile } from './storage.js'
import { sha, fetchBytes, official } from './catalog.js'
import {
  FileDigest,
  patch_progress,
  patch_choice,
  check_patch_selection,
  patch_recipe,
  validate_save_path,
  needs_save_write,
} from './pkg/shinki_emu_manager_web.js'

const rootKey = (id) => 'patch-backup:' + id
const strings = (zh, en, ja) =>
  ({ zh, ja })[(localStorage.language || navigator.language).split('-')[0]] ??
  en
const pathParts = (path) => {
  validate_save_path(path)
  const parts = path.split('/')
  if (
    parts.some(
      (p) =>
        p.toLowerCase() === '.shinki' || p.endsWith('.') || p.endsWith(' '),
    )
  )
    throw Error('Invalid output path')
  return parts
}
async function directories(root, parts, create = false) {
  for (const part of parts)
    root = await root.getDirectoryHandle(part, { create })
  return root
}
async function read(root, path) {
  const parts = pathParts(path),
    name = parts.pop()
  try {
    const parent = await directories(root, parts)
    return await (await parent.getFileHandle(name)).getFile()
  } catch (e) {
    if (e.name === 'NotFoundError') return null
    throw e
  }
}
async function digest(file) {
  if (file === null) return null
  const chunk = 4 * 1024 * 1024
  if (file.size <= chunk) return sha(await file.arrayBuffer())
  const digest = new FileDigest()
  try {
    for (let at = 0; at < file.size; at += chunk) {
      digest.push(
        new Uint8Array(await file.slice(at, at + chunk).arrayBuffer()),
      )
    }
  } catch (e) {
    digest.free()
    throw e
  }
  return digest.finish()
}
async function write(root, path, content) {
  const parts = pathParts(path),
    name = parts.pop()
  const parent = await directories(root, parts, content !== null)
  if (content === null) return parent.removeEntry(name)
  const file = await parent.getFileHandle(name, { create: true })
  const stream = await file.createWritable()
  try {
    await stream.write(content)
    await stream.close()
  } catch (e) {
    await stream.abort().catch(() => {})
    throw e
  }
}
async function permission(handle, mode) {
  if (!handle || (await handle.requestPermission({ mode })) !== 'granted')
    throw Error('Directory permission required')
}
async function journal(root, id) {
  const ref = await state(rootKey(id))
  if (!ref) return null
  if (
    !/^[a-f0-9-]{36}$/.test(ref.run) ||
    !root ||
    !(await root.isSameEntry(ref.root))
  )
    throw Error('Backup belongs to another game')
  const folder = await directories(root, ['.shinki', 'backup', ref.run])
  const file = await read(folder, 'manifest.json')
  if (!file || (await digest(file)) !== ref.digest)
    throw Error('Backup manifest changed')
  const data = JSON.parse(await file.text())
  if (data.game !== id || data.run !== ref.run)
    throw Error('Backup identity mismatch')
  return { folder, data, ref }
}
async function backup(game, outputs, source, signal, notify) {
  const snapshot = new Map(
    source.map(({ path, file }) => [path.toLowerCase(), file]),
  )
  const run = crypto.randomUUID()
  const root = game.handle
  const folder = await directories(root, ['.shinki', 'backup', run], true)
  const files = []
  for (const row of outputs) {
    signal.throwIfAborted()
    const original = await read(root, row.path)
    const initial = snapshot.get(row.path.toLowerCase()) ?? null
    if (row.source && initial === row.bytes) continue
    const before = await digest(original)
    if ((await digest(initial)) !== before)
      throw Error('File changed during conversion')
    if (before === row.sha256) continue
    if (original) {
      await write(folder, 'files/' + row.path, original)
      if ((await digest(await read(folder, 'files/' + row.path))) !== before)
        throw Error('Backup verification failed')
    }
    files.push({ path: row.path, before, after: row.sha256 })
    notify('Backup', files.length, outputs.length)
  }
  if (!files.length) return null
  const data = { game: game.id, run, files }
  const manifest = new Blob([JSON.stringify(data)])
  await write(folder, 'manifest.json', manifest)
  const ref = { run, digest: await digest(manifest), root, pending: true }
  if ((await digest(await read(folder, 'manifest.json'))) !== ref.digest)
    throw Error('Backup verification failed')
  await state(rootKey(game.id), ref)
  return { folder, data, ref }
}
async function restore(game, log, notify) {
  // Verify all sources and destinations before changing anything. If this
  // process is interrupted, the same hash checks allow a later retry.
  const pending = []
  for (const row of log.data.files) {
    const current = await digest(await read(game.handle, row.path))
    if (!needs_save_write(row.after, current, row.before)) continue
    const previous =
      row.before === null ? null : await read(log.folder, 'files/' + row.path)
    if ((await digest(previous)) !== row.before)
      throw Error('Backup integrity check failed')
    pending.push([row, previous])
  }
  await state(rootKey(game.id), { ...log.ref, pending: true })
  let done = 0
  for (const [row, previous] of pending) {
    const current = await digest(await read(game.handle, row.path))
    if (needs_save_write(row.after, current, row.before))
      await write(game.handle, row.path, previous)
    if ((await digest(await read(game.handle, row.path))) !== row.before)
      throw Error('Restore verification failed')
    notify('Restore', ++done, pending.length)
  }
  await write(
    log.folder,
    'restored.json',
    new Blob([JSON.stringify({ at: Date.now() })]),
  )
  await state(rootKey(game.id), null)
}
async function publish(game, rows, source, profile, signal, notify) {
  const prior = await state(rootKey(game.id))
  if (prior?.pending)
    throw Error('Interrupted write. Restore the backup first.')
  const log = await backup(game, rows, source, signal, notify)
  if (!log) return
  const output = new Map(rows.map((r) => [r.path, r.bytes]))
  try {
    // A rename may read a source that this run is also replacing.
    // Its immutable backup stays readable after the original is committed.
    const saved = new Map(
      log.data.files.filter((f) => f.before).map((f) => [f.before, f.path]),
    )
    for (const row of rows) {
      if (row.source && saved.has(row.sha256)) {
        const file = await read(log.folder, 'files/' + saved.get(row.sha256))
        if ((await digest(file)) !== row.sha256)
          throw Error('Backup integrity check failed')
        output.set(row.path, file)
      }
    }
    let done = 0
    for (const row of log.data.files) {
      signal.throwIfAborted()
      const current = await digest(await read(game.handle, row.path))
      if (needs_save_write(row.before, current, row.after))
        await write(game.handle, row.path, output.get(row.path))
      if ((await digest(await read(game.handle, row.path))) !== row.after)
        throw Error('Write verification failed')
      notify('Write', ++done, log.data.files.length)
      signal.throwIfAborted()
    }
    await write(
      log.folder,
      'completed.json',
      new Blob([JSON.stringify({ at: Date.now() })]),
    )
    await state(rootKey(game.id), { ...log.ref, profile, pending: false })
  } catch (error) {
    try {
      await restore(game, log, notify)
    } catch (e) {
      throw Error('Incomplete transaction. Restore required. ' + e)
    }
    throw error
  }
}
async function allocate(parent, name) {
  for (let i = 0; i < 1000; i++) {
    const candidate = name + ' - ShinkiEMU' + (i ? ' ' + i : '')
    try {
      await parent.getDirectoryHandle(candidate)
    } catch (e) {
      if (e.name === 'TypeMismatchError') continue
      if (e.name !== 'NotFoundError') throw e
      return parent.getDirectoryHandle(candidate, { create: true })
    }
  }
  throw Error('Cannot create output directory')
}
async function execute(inputs, signal, notify) {
  signal.throwIfAborted()
  const worker = new Worker('patch-worker.js', { type: 'module' })
  try {
    const { files, result } = await new Promise((resolve, reject) => {
      signal.addEventListener('abort', () => reject(signal.reason), {
        once: true,
      })
      worker.onerror = (e) => reject(Error(e.message))
      worker.onmessage = ({ data }) => {
        try {
          if (data.progress) {
            patch_progress(JSON.stringify(data.progress))
            const { phase, completed, total } = data.progress
            notify(phase, completed, total)
          } else if (data.error) reject(Error(data.error))
          else resolve(data)
        } catch (e) {
          reject(e)
        }
      }
      worker.postMessage(inputs)
    })
    const references = new Map()
    for (const root of ['game', 'patch']) {
      for (const { path, file } of inputs[root])
        references.set('/' + root + '/' + path, file)
    }
    const used = new Set()
    for (const row of files) {
      pathParts(row.path)
      const key = row.path.toLowerCase()
      if (used.has(key)) throw Error('Output collision')
      used.add(key)
      signal.throwIfAborted()
      if (row.source) {
        row.bytes = references.get(row.source)
        if (!row.bytes || row.bytes.size !== row.size)
          throw Error('Invalid input reference')
      }
      const hash = row.source ? await digest(row.bytes) : await sha(row.bytes)
      if (row.path !== 'shinki-patch-result.json' && hash !== row.sha256)
        throw Error('Output hash mismatch')
      row.sha256 = hash
    }
    return { files, result }
  } finally {
    worker.terminate()
  }
}
async function scripts(recipe, signal, notify) {
  const resources = await state('patch-resources')
  const items = resources.filter(
    (f) =>
      f.path === 'patches/' + recipe.recipe.script ||
      f.path.startsWith('patches/common/'),
  )
  const scripts = []
  for (let i = 0; i < items.length; i += 4) {
    await Promise.all(
      items.slice(i, i + 4).map(async (f) => {
        scripts.push({
          path: f.path.slice(8),
          file: new Blob([await fetchBytes(official + f.path, f, signal)]),
        })
      }),
    )
  }
  const downloads = []
  for (const item of recipe.downloads ?? []) {
    signal.throwIfAborted()
    notify(
      new URL(item.url).hostname,
      downloads.length,
      recipe.downloads.length,
    )
    downloads.push({
      path: item.sha256.toLowerCase(),
      file: new Blob([await fetchBytes(item.url, item, signal)]),
    })
  }
  return {
    scripts,
    downloads,
    plan: {
      entry: recipe.recipe.script,
      releases: recipe.releases,
      downloads: recipe.downloads ?? [],
    },
  }
}
export function patchIO({
  games,
  inventory,
  draw,
  entries,
  open,
  coreFor,
  validate,
}) {
  let selection = {},
    handles = {},
    running,
    completed,
    profile
  const status = { query: '', filter: 'all' }
  function choose(key, value) {
    selection = JSON.parse(patch_choice(JSON.stringify(selection), key, value))
    completed = null
  }
  const selected = () =>
    games.find((g) => !g.excluded && g.id === selection.game)
  function notify(phase, completed, total) {
    Object.assign(selection, { phase, completed, total })
    draw()
  }
  async function run(recovery, signal) {
    const game = selected()
    if (!game) throw Error('SHINKI_EMU_GAME_NOT_FOUND')
    if (recovery || selection.inPlace)
      await permission(game.handle, 'readwrite')
    else if (game.handle) await permission(game.handle, 'read')
    if (recovery) {
      const log = await journal(game.handle, game.id)
      if (!log) throw Error('No backup')
      await restore(game, log, notify)
      completed = game.handle
      profile = null
      selection.result = completed.name
      selection.step = 5
      selection.inPlace = true
      selection.backup = false
      selection.phase = strings('已恢复', 'Restored', '復元しました')
      return
    }
    check_patch_selection(JSON.stringify(selection))
    if (
      !selection.inPlace &&
      (!handles.output ||
        (await game.handle?.resolve(handles.output)) ||
        (await handles.patch?.resolve(handles.output)))
    )
      throw Error('Choose a destination outside the input directories')
    const inputs = handles.script
      ? {
          scripts: [{ path: handles.script.name, file: handles.script }],
          downloads: [],
          plan: { entry: handles.script.name, releases: [], downloads: [] },
        }
      : await scripts(
          JSON.parse(
            patch_recipe(
              selection.script,
              JSON.stringify(game),
              JSON.stringify(inventory()),
            ),
          ),
          signal,
          notify,
        )
    const core = coreFor(game)
    if (core?.spec.patchTransform === 1)
      inputs.core = { glue: core.glue, wasm: core.wasm }
    inputs.game = await entries(game)
    inputs.patch = handles.patch ? await list(handles.patch) : inputs.game
    const { files, result } = await execute(inputs, signal, notify)
    signal.throwIfAborted()
    if (selection.inPlace) {
      if (!game.handle) throw Error('Directory permission required')
      if (core) validate(game, result.profile)
      const saved = (await state('writes:' + game.id)) ?? {}
      const known = new Set(
        Object.keys(saved).map((path) => path.toLowerCase()),
      )
      for (const row of files) {
        if (
          !isUserFile(row.path, core?.spec.userFiles ?? []) &&
          !known.has(row.path.toLowerCase())
        )
          continue
        if (row.sha256 !== (await digest(await read(game.handle, row.path))))
          throw Error('Cannot patch a user save')
      }
      await publish(game, files, inputs.game, result.profile, signal, notify)
      selection.backup = !!(await state(rootKey(game.id)))
      completed = game.handle
    } else {
      const target = await allocate(handles.output, game.name)
      const written = []
      try {
        for (const row of files) {
          signal.throwIfAborted()
          if (await read(target, row.path)) throw Error('Output conflict')
          await write(target, row.path, row.bytes)
          if ((await digest(await read(target, row.path))) !== row.sha256)
            throw Error('Write verification failed')
          written.push(row)
          notify('Write', written.length, files.length)
        }
        signal.throwIfAborted()
      } catch (error) {
        // Never recursively delete an output folder. Only undo our own
        // verified files. Concurrently changed files survive cleanup.
        for (const row of written.reverse()) {
          if ((await digest(await read(target, row.path))) !== row.sha256)
            continue
          await write(target, row.path, null)
          const parts = pathParts(row.path)
          parts.pop()
          while (parts.length) {
            const name = parts.pop()
            try {
              await (await directories(target, parts)).removeEntry(name)
            } catch {
              break
            }
          }
        }
        try {
          await handles.output.removeEntry(target.name)
          selection.rolledBack = true
        } catch {}
        throw error
      }
      completed = target
    }
    selection.phase = result.id
    selection.result = completed.name
    selection.step = 5
    profile = result.profile
  }
  async function action(op, value) {
    if (op === 'cancel') {
      running?.abort()
      return
    }
    if (running) return
    if (op === 'open' && completed) {
      await open(completed, profile, selection.inPlace)
      return
    }
    if (op === 'query' || op === 'filter') status[op] = value
    if (op === 'game') {
      if (selection.game !== value || selection.step === 5) {
        handles = {}
        completed = null
        selection = { game: value, inPlace: false }
      }
      const saved = await state(rootKey(value))
      if (selection.game === value) selection.backup = !!saved
    }
    if (op === 'script') {
      const input = document.getElementById('script')
      input.value = ''
      input.onchange = () => {
        if (input.files[0] && !running) {
          handles.script = input.files[0]
          choose('script', handles.script.name)
          draw()
        }
      }
      input.click()
    }
    if (op === 'recipe') {
      handles.script = null
      choose('recipe', value)
    }
    if (op === 'directory') {
      if (!['patch', 'output'].includes(value)) throw Error('Invalid directory')
      const folder = await showDirectoryPicker({
        mode: value === 'output' ? 'readwrite' : 'read',
      })
      handles[value] = folder
      choose(value, folder.name)
    }
    if (op === 'mode') choose('mode', value)
    if (op === 'start' || op === 'restore') {
      if (
        op === 'start' &&
        selection.inPlace &&
        !confirm(
          strings(
            '将逐文件修改原目录，先写入 .shinki/backup 备份和恢复日志。断电或关闭标签页可能中断操作。继续？',
            'Back up files and the recovery journal under .shinki/backup, then replace originals one by one? Power loss or closing this tab can interrupt writes.',
            '元のファイルをバックアップしてから順に変更します。停電やタブを閉じると中断します。続けますか？',
          ),
        )
      )
        return
      if (
        op === 'restore' &&
        !confirm(
          strings(
            '将逐文件恢复原目录。断电或关闭标签页可能中断操作，重新恢复可继续。遇到外部修改将停止。继续？',
            'Restore originals file by file? Power loss or closing this tab may interrupt recovery. Retry to resume. External changes stop recovery.',
            '元のファイルを順に復元します。停電やタブを閉じると中断します。再度復元すると続行できます。続けますか？',
          ),
        )
      )
        return
      patch_progress('')
      running = new AbortController()
      selection.running = true
      selection.error = ''
      selection.step = 4
      selection.rolledBack = false
      draw()
      try {
        await navigator.locks.request(
          'shinki:' + selection.game,
          { ifAvailable: true },
          async (lock) => {
            if (!lock) throw Error('Game in use')
            await run(op === 'restore', running.signal)
          },
        )
      } catch (e) {
        selection.error = String(e)
        if (selection.error.includes('SHINKI_EMU_PATCH_RELEASE_MISMATCH'))
          selection.mismatch = true
        selection.backup = !!(await state(rootKey(selection.game)))
      } finally {
        running = null
        selection.running = false
      }
    }
    draw()
  }
  return {
    action,
    view: () => ({ ...status, ...selection }),
    busy: () => !!running,
  }
}
