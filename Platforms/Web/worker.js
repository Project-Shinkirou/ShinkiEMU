// SPDX-License-Identifier: MPL-2.0
// Browser platform bindings adapted from xmoezzz/ethornell-rs (b1d5f3a), platform/wasm.
import { presentation } from './gpu.js'
import { instantiate } from './core-loader.js'
let adapter,
  query,
  module,
  draw,
  period = 0,
  lastDraw = -Infinity,
  startedAt = 0,
  frames = 0,
  presented = 0,
  output,
  revision = 0
async function configure(plan) {
  const ticket = ++revision
  function failed(reason) {
    if (stopped || ticket !== revision) return
    draw?.destroy()
    draw = null
    postMessage({ type: 'effect', active: false, error: String(reason) })
  }
  try {
    const next = await presentation(output, plan, failed)
    if (ticket !== revision || stopped) {
      next?.destroy()
      return
    }
    draw?.destroy()
    next?.activate()
    draw = next
    period = plan.period
    lastDraw = -Infinity
    postMessage({ type: 'effect', active: !!next })
  } catch (e) {
    failed(e)
  }
}
async function load(message) {
  ;({ module, adapter, query } = await instantiate(message))
  await start(message)
}
let capture = false,
  menuRequested = false
const readSurface = () => {
  const copy = new OffscreenCanvas(canvas.width, canvas.height)
  const ctx = copy.getContext('2d')
  ctx.drawImage(canvas, 0, 0)
  return new Uint8Array(
    ctx.getImageData(0, 0, canvas.width, canvas.height).data.buffer,
  )
}

const files = [] // id -> File, the order handed to adapter
const reader = new FileReaderSync()
let engine = null
let canvas = null

let pendingSize
let stopped = false
let feed = null

function stopAudio() {
  if (!feed) return
  feed.onmessage = null
  feed.close()
  feed = null
}

// --- Functions the wasm module imports from the worker's global scope ----

const readAt = (id, offset, out) => {
  const file = files[id]
  if (!file) throw new Error(`no file ${id}`)
  const bytes = reader.readAsArrayBuffer(
    file.slice(offset, offset + out.length),
  )
  out.set(new Uint8Array(bytes))
  return bytes.byteLength
}

// --- Engine loop ----------------------------------------------------------

const nextFrame = globalThis.requestAnimationFrame
  ? (callback) => requestAnimationFrame(callback)
  : (callback) => setTimeout(() => callback(performance.now()), 16)

function report(error) {
  if (stopped) return
  stopped = true
  stopAudio()
  engine?.free()
  engine = null
  postMessage({
    type: 'error',
    message: String(error && error.message ? error.message : error),
  })
}

function drainEvents() {
  for (;;) {
    const event = engine.pollEvent()
    if (!event) return
    const { kind, requestId, code, text } = event
    event.free()
    if (kind === 5) {
      postMessage({
        type: 'dialog',
        id: requestId,
        payload: engine.requestPayload(requestId),
      })
    } else if (kind === 2) {
      postMessage({ type: 'confirm', id: requestId, code, text })
    } else if (kind === 3) {
      stopped = true
      stopAudio()
      engine?.free()
      engine = null
      postMessage({ type: 'closed' })
      return
    } else if (kind === 4) {
      postMessage({ type: 'title', text })
    } else {
      console.info(`CoreKit: ${text}`)
    }
  }
}

function frame(now) {
  if (stopped) return
  try {
    engine.step(now)
    // WebGL may discard the back buffer at the end of this frame.
    if (menuRequested) {
      menuRequested = false
      try {
        const data = readSurface()
        postMessage(
          { type: 'menu', width: canvas.width, height: canvas.height, data },
          [data.buffer],
        )
      } catch (e) {
        console.warn(String(e))
      }
      engine.pause(1)
    }
    frames++
    if (!draw) presented++
    else if (now - lastDraw >= period - 0.5) {
      try {
        if (draw(canvas)) presented++
      } catch (e) {
        draw.destroy()
        draw = null
        postMessage({ type: 'effect', active: false, error: String(e) })
      }
      lastDraw = now
    }
    if (!startedAt) startedAt = now
    if (now - startedAt >= 1000) {
      postMessage({
        type: 'performance',
        width: canvas.width,
        height: canvas.height,
        fps: Math.round((frames * 1000) / (now - startedAt)),
        displayed: Math.round((presented * 1000) / (now - startedAt)),
      })
      startedAt = now
      frames = presented = 0
    }
    if (capture) {
      capture = false
      postMessage({ type: 'surface', size: engine.snapshot().byteLength })
    }
    drainEvents()
  } catch (error) {
    report(error)
    return
  }
  nextFrame(frame)
}

function guarded(action) {
  if (!engine || stopped) return
  try {
    action()
    drainEvents()
  } catch (error) {
    report(error)
  }
}

// A private reply channel identifies one submission, even after a session reopens.
function commitFile(path, bytes) {
  return new Promise((resolve, reject) => {
    const { port1, port2 } = new MessageChannel()
    const finish = (ok) => {
      clearTimeout(timeout)
      port1.close()
      resolve(ok === true)
    }
    const timeout = setTimeout(() => finish(false), 30000)
    port1.onmessage = (event) => finish(event.data)
    port1.onmessageerror = () => finish(false)
    try {
      postMessage({ type: 'persist', path, bytes }, [port2])
    } catch (error) {
      clearTimeout(timeout)
      port1.close()
      port2.close()
      reject(error)
    }
  })
}

async function start(message) {
  files.push(...message.files)
  output = message.output
  canvas = message.canvas
  await configure(message.display)
  canvas.width = message.width
  canvas.height = message.height
  const write = (path, bytes) =>
    postMessage({ type: 'persist', path, bytes: bytes.slice() })
  const remove = (path) => postMessage({ type: 'persist', path, bytes: null })
  engine = await adapter.open(module, query, {
    ...message,
    // Portable file services require a Map. Legacy adapters receive their original pairs.
    saves: typeof module.openPortableSession === 'function'
      ? new Map(message.saves)
      : message.saves,
    audioClock: message.audioPort && message.sampleRate === 48000 ? 1 : 0,
    commitFile: message.fileCommit === 1 ? commitFile : undefined,
    asyncText:true,
    canvas,
    readAt,
    write,
    remove,
    readSurface,
    onDialogue: (text) => {
      if (typeof text === 'string' && text.length <= 6000)
        postMessage({ type: 'dialogue', text })
    },
  })
  if (pendingSize) resize(pendingSize)
  if (message.audioPort) {
    // The AudioWorklet asks for frames; render and transfer them.
    feed = message.audioPort
    let epoch
    feed.onmessage = ({ data }) => {
      if (!engine || stopped || !feed) return
      try {
        if (data?.type === 'played') {
          if (epoch !== undefined && data.epoch === epoch)
            module.acknowledgeAudio(epoch, data.played)
          return
        }
        if (!Number.isSafeInteger(data) || data <= 0 || data > 16384) return
        const chunk = new Float32Array(data * 2)
        const meta = module.renderAudio?.(chunk)
        if (meta && typeof module.acknowledgeAudio === 'function') {
          epoch = meta.epoch
          feed.postMessage({ chunk, epoch, frames: meta.frames }, [chunk.buffer])
        } else {
          feed.postMessage(chunk, [chunk.buffer])
        }
      } catch (error) {
        report(error)
      }
    }
  }
  drainEvents()
  if (stopped) return
  if (
    typeof engine.control === 'function' &&
    typeof engine.menuActions === 'function'
  ) {
    const actions = engine.menuActions()
    if (Array.isArray(actions)) postMessage({ type: 'actions', actions })
  }
  postMessage({ type: 'started', gamepad:!!engine.gamepad, methods: engine.methods || [] })
  nextFrame(frame)
}

function resize(message) {
  if (!engine) {
    pendingSize = message
    return
  }
  pendingSize = null
  guarded(() => {
    canvas.width = message.width
    canvas.height = message.height
    engine.resize(message.width, message.height)
  })
}

onmessage = (event) => {
  const message = event.data
  switch (message.type) {
    case 'display':
      void configure(message.plan)
      break
    case 'menu':
      menuRequested = true
      break
    case 'snapshot':
      capture = true
      break
    case 'start':
      load(message).catch(report)
      break
    case 'input':
      guarded(() =>
        engine.input(
          message.kind,
          message.x,
          message.y,
          message.code,
          message.value,
        ),
      )
      break
    case 'resize':
      resize(message)
      break
    case 'pause':
      menuRequested = false
      guarded(() => engine.pause(message.mask))
      break
    case 'extension-call': {
      const port = event.ports[0]
      Promise.resolve().then(() => {
        if (stopped || !engine?.invoke) throw Error('Callback unavailable')
        return engine.invoke(message.call.name,message.call.args)
      }).then(value=>port.postMessage({value}),e=>port.postMessage({error:String(e)}))
        .finally(()=>port.close())
      break
    }
    case 'control':
      if (!engine || stopped) return
      try {
        engine.control(message.id)
      } catch {
        postMessage({
          type: 'action-error',
          message: 'SHINKI_EMU_ENGINE_ACTION_UNAVAILABLE',
        })
      }
      break
    case 'answer':
      guarded(() => engine.completeRequest(message.id, message.result))
      break
    case 'dialog':
      guarded(() => engine.completeDialog(message.id, message.response))
      break
    case 'close':
      guarded(() => engine.requestClose())
      break
  }
}
