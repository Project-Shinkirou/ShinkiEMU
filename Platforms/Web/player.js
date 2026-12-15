// SPDX-License-Identifier: MPL-2.0
// Browser platform bindings adapted from xmoezzz/ethornell-rs (b1d5f3a), platform/wasm.
import { sample_pad, backing_size } from './pkg/shinki_emu_manager_web.js'
const $ = (id) => document.getElementById(id)
let worker,
  audio,
  queue = Promise.resolve(),
  error,
  sessionEvent,
  started = false,
  finished = false,
  settle,
  cleanup,
  padFrame
function status(text) {
  $('status').textContent = text
}
async function finish(message) {
  if (finished) return
  finished = true
  worker?.terminate()
  try {
    await queue
    if (started) await sessionEvent(message ? 'error' : 'closed')
    settle(message || error)
  } catch (reason) {
    settle(reason)
  }
}

export async function play(core, entries, storage, font, settings, notify) {
  const title = document.title
  started = finished = false
  error = worker = audio = cleanup = undefined
  queue = Promise.resolve()
  sessionEvent = notify
  const completion = new Promise((resolve) => {
    settle = resolve
  })
  try {
    await open(core, entries, storage, font, settings)
    const problem = await completion
    if (problem) throw problem
  } finally {
    finished = true
    worker?.terminate()
    cleanup?.()
    cancelAnimationFrame(padFrame)
    if (audio) await audio.context.close().catch(() => {})
    if (document.fullscreenElement === $('stage'))
      await document.exitFullscreen().catch(() => {})
    if (dialog.open) dialog.close()
    $('exit').onclick = $('full').onclick = null
    $('stage').hidden = true
    // OffscreenCanvas transfers ownership permanently. Replace only the
    // presentation surface; preserve the running Manager and its grants.
    const surface = $('screen')
    surface.replaceWith(surface.cloneNode(false))
    document.title = title
    $('canvas').hidden = false
    $('canvas').focus()
    sessionEvent = settle = cleanup = audio = worker = undefined
  }
}
async function open(core, entries, storage, font, settings) {
  audio = await startAudio(settings)
  $('stage').hidden = false
  $('canvas').hidden = true
  const canvas = $('screen')
  const size = backingSize(canvas)
  const offscreen = canvas.transferControlToOffscreen()
  worker = new Worker('worker.js', { type: 'module' })
  worker.onerror = (e) => finish(e.message || 'Worker failed')
  worker.onmessage = (e) => {
    if (e.data.type === 'persist') {
      const { path, bytes } = e.data
      queue = queue
        .then(() => storage.persist(path, bytes))
        .catch((reason) => {
          error = reason
          status('Save sync failed · ' + reason)
        })
    } else if (e.data.type === 'error') finish(e.data.message)
    else onWorkerMessage(e)
  }
  $('exit').onclick = () => worker.postMessage({ type: 'close' })
  $('full').onclick = () =>
    document.fullscreenElement
      ? document.exitFullscreen()
      : $('stage').requestFullscreen()
  worker.postMessage(
    {
      type: 'start',
      ...core,
      files: entries.map((e) => e.file),
      paths: entries.map((e) => e.path),
      saves: storage.saves,
      font,
      settings,
      silent: !audio,
      hidpiText: true,
      sampleRate: audio?.context.sampleRate,
      canvas: offscreen,
      audioPort: audio?.port,
      ...size,
    },
    audio ? [offscreen, audio.port] : [offscreen],
  )
  cleanup = attachInput(canvas, size)
  canvas.focus()
}

const MOVE = 1,
  DOWN = 2,
  UP = 3,
  KEY_DOWN = 4,
  KEY_UP = 5,
  WHEEL = 6,
  CANCEL = 7
const LEFT = 1,
  RIGHT = 2

async function startAudio(settings) {
  if (settings.silent) return null
  const context = new AudioContext()
  try {
    await context.audioWorklet.addModule('audio-worklet.js')
  } catch (e) {
    await context.close()
    throw e
  }
  const node = new AudioWorkletNode(context, 'shinki-output', {
    outputChannelCount: [2],
  })
  node.connect(context.destination)
  const channel = new MessageChannel()
  node.port.postMessage({ port: channel.port1 }, [channel.port1])
  return { context, port: channel.port2 }
}

function backingSize(canvas) {
  const scale = window.devicePixelRatio || 1
  const [width, height] = backing_size(
    Math.max(1, Math.round(canvas.clientWidth * scale)),
    Math.max(1, Math.round(canvas.clientHeight * scale)),
  )
  return { width, height }
}

function onWorkerMessage(event) {
  const message = event.data
  switch (message.type) {
    case 'started':
      queue = queue
        .then(async () => {
          await sessionEvent('started')
          started = true
        })
        .catch((reason) => {
          error = reason
          status(String(reason))
        })
      status('')
      pollGamepad()
      break
    case 'title':
      document.title = message.text || 'ShinkiEMU'
      break
    case 'confirm':
      confirmPrompt(message)
      break
    case 'dialog':
      inputPrompt(message.id, JSON.parse(message.payload))
      break
    case 'closed':
      finish()
      break
    case 'error':
      finish(message.message)
      break
  }
}

// --- Input ---------------------------------------------------------------

function send(kind, x = 0, y = 0, code = 0, value = 0) {
  worker.postMessage({ type: 'input', kind, x, y, code, value })
}

// The browser exposes W3C standard button indices. Manager owns mapping,
// dead zones and edge detection. This host translates keys to the core's VKs.
const virtualKeys = {
  enter: 13,
  return: 13,
  confirm: 13,
  escape: 27,
  esc: 27,
  cancel: 27,
  space: 32,
  tab: 9,
  backspace: 8,
  arrow_left: 37,
  left: 37,
  arrow_right: 39,
  right: 39,
  arrow_up: 38,
  up: 38,
  arrow_down: 40,
  down: 40,
  page_up: 33,
  page_down: 34,
  delete: 46,
  home: 36,
  end: 35,
  control: 17,
  control_left: 17,
  control_right: 17,
  shift: 16,
  shift_left: 16,
  shift_right: 16,
  alt: 18,
  alt_left: 18,
  alt_right: 18,
}
export function readPad() {
  let pad
  if (document.hasFocus() && !document.hidden && !$('prompt').open) {
    try {
      pad = Array.from(navigator.getGamepads?.() ?? []).find(
        (p) => p?.mapping === 'standard',
      )
    } catch {}
  }
  const buttons =
    pad?.buttons.reduce(
      (mask, b, i) => (b.pressed ? mask | (1 << i) : mask),
      0,
    ) ?? 0
  return { pad, buttons }
}
function pollGamepad() {
  if (finished) return
  padFrame = requestAnimationFrame(pollGamepad)
  const { pad, buttons } = readPad()
  const events = sample_pad(buttons, pad?.axes[0] ?? 0, pad?.axes[1] ?? 0)
  if (events)
    for (const [key, pressed] of JSON.parse(events)) {
      const code =
        virtualKeys[key] ??
        (/^[a-z]$/.test(key)
          ? key.toUpperCase().charCodeAt(0)
          : /^f(1[0-2]|[1-9])$/.test(key)
            ? 111 + Number(key.slice(1))
            : 0)
      if (code) send(pressed ? KEY_DOWN : KEY_UP, 0, 0, code)
    }
}
function attachInput(canvas, size) {
  const point = (event) => {
    const rect = canvas.getBoundingClientRect()
    return [
      ((event.clientX - rect.left) * size.width) / rect.width,
      ((event.clientY - rect.top) * size.height) / rect.height,
    ]
  }
  const button = (event) =>
    event.button === 2 ? RIGHT : event.button === 0 ? LEFT : 0
  canvas.addEventListener('pointermove', (event) => send(MOVE, ...point(event)))
  canvas.addEventListener('pointerdown', (event) => {
    const code = button(event)
    if (!code) return
    canvas.setPointerCapture(event.pointerId)
    send(MOVE, ...point(event))
    send(DOWN, ...point(event), code)
  })
  canvas.addEventListener('pointerup', (event) => {
    const code = button(event)
    if (code) send(UP, ...point(event), code)
  })
  canvas.addEventListener('pointercancel', (event) =>
    send(CANCEL, ...point(event)),
  )
  canvas.addEventListener('contextmenu', (event) => event.preventDefault())
  canvas.addEventListener(
    'wheel',
    (event) => {
      event.preventDefault()
      if (event.deltaY)
        send(WHEEL, ...point(event), 0, event.deltaY < 0 ? 1 : -1)
    },
    { passive: false },
  )
  // Keys use Windows virtual-key codes, which keyCode still reports.
  const key = (kind) => (event) => {
    if ($('prompt').open || event.metaKey || !event.keyCode) return
    if ([9, 13, 27, 32, 33, 34, 37, 38, 39, 40].includes(event.keyCode))
      event.preventDefault()
    send(kind, 0, 0, event.keyCode)
  }
  const controller = new AbortController()
  const { signal } = controller
  window.addEventListener('keydown', key(KEY_DOWN), { signal })
  window.addEventListener('keyup', key(KEY_UP), { signal })
  let resizing = 0
  function resize() {
    cancelAnimationFrame(resizing)
    resizing = requestAnimationFrame(() => {
      if (!canvas.clientWidth || !canvas.clientHeight) return
      const next = backingSize(canvas)
      if (next.width === size.width && next.height === size.height) return
      size = next
      worker.postMessage({ type: 'resize', ...size })
    })
  }
  const observer = new ResizeObserver(resize)
  observer.observe(canvas)
  window.addEventListener('resize', resize, { signal })
  function watchScale() {
    matchMedia(
      '(resolution: ' + window.devicePixelRatio + 'dppx)',
    ).addEventListener(
      'change',
      () => {
        resize()
        watchScale()
      },
      { once: true, signal },
    )
  }
  watchScale()
  document.addEventListener(
    'visibilitychange',
    () => {
      worker.postMessage({ type: 'pause', mask: document.hidden ? 1 : 0 })
      if (audio)
        document.hidden ? audio.context.suspend() : audio.context.resume()
    },
    { signal },
  )
  return () => {
    controller.abort()
    observer.disconnect()
    cancelAnimationFrame(resizing)
  }
}

// --- Dialogs -------------------------------------------------------------

const dialog = $('prompt')

function openPrompt(title, text, fields, buttons) {
  $('prompt-title').textContent = title || ''
  $('prompt-text').textContent = text || ''
  $('prompt-fields').replaceChildren(...fields)
  $('prompt-buttons').replaceChildren(
    ...buttons.map(({ label, primary, action }) => {
      const element = document.createElement('button')
      element.textContent = label
      element.value = label
      if (primary) element.className = 'primary'
      element.addEventListener('click', (event) => {
        event.preventDefault()
        dialog.close()
        action()
        $('screen').focus()
      })
      return element
    }),
  )
  dialog.showModal()
}

// A message (code 0) or a yes/no question (code 1); for Sys80:3C, yes retries.
function confirmPrompt({ id, code, text }) {
  const answer = (result) => () =>
    worker.postMessage({ type: 'answer', id, result })
  const buttons =
    code === 0
      ? [{ label: 'OK', primary: true, action: answer(1) }]
      : [
          { label: 'No', action: answer(0) },
          { label: 'Yes', primary: true, action: answer(1) },
        ]
  dialog.oncancel = (event) => {
    event.preventDefault()
  }
  openPrompt(document.title, text, [], buttons)
}

function textField(label, value, maxBytes, numeric) {
  const wrapper = document.createElement('label')
  wrapper.textContent = label || ''
  const input = document.createElement('input')
  input.value = value || ''
  if (numeric) input.inputMode = 'numeric'
  // The engine enforces the Shift-JIS byte limit; this only hints at it.
  if (maxBytes) input.maxLength = maxBytes
  wrapper.append(input)
  return { wrapper, input }
}

function inputPrompt(id, request) {
  const respond = (response) =>
    worker.postMessage({
      type: 'dialog',
      id,
      response: JSON.stringify(response),
    })
  const cancel = () => respond({ accepted: false })
  dialog.oncancel = (event) => {
    event.preventDefault()
    dialog.close()
    cancel()
  }
  const cancelButton = { label: 'Cancel', action: cancel }
  switch (request.type) {
    case 'input': {
      const fields = request.fields.map((field) =>
        textField(
          request.fields.length > 1 ? field.label : '',
          field.initial,
          field.max_bytes,
          field.numeric,
        ),
      )
      openPrompt(
        request.title,
        '',
        fields.map((field) => field.wrapper),
        [
          cancelButton,
          {
            label: 'OK',
            primary: true,
            action: () =>
              respond({
                accepted: true,
                texts: fields.map((field) => field.input.value),
              }),
          },
        ],
      )
      break
    }
    case 'segmented': {
      const fields = Array.from({ length: request.segments }, (_, index) =>
        textField(`${index + 1}`, '', request.max_bytes, request.numeric),
      )
      openPrompt(
        request.title,
        request.prompt,
        fields.map((field) => field.wrapper),
        [
          cancelButton,
          {
            label: 'OK',
            primary: true,
            action: () =>
              respond({
                accepted: true,
                texts: fields.map((field) => field.input.value),
              }),
          },
        ],
      )
      break
    }
    case 'select': {
      const list = document.createElement('div')
      list.className = 'options'
      request.options.forEach((option, index) => {
        const element = document.createElement('button')
        element.type = 'button'
        element.textContent = option
        element.addEventListener('click', () => {
          dialog.close()
          respond({ accepted: true, index })
          $('screen').focus()
        })
        list.append(element)
      })
      openPrompt(request.title, request.prompt, [list], [cancelButton])
      break
    }
    case 'date': {
      const fields = request.fields.map((value, index) =>
        textField(`${index + 1}`, value, 10, false),
      )
      const month = textField(
        'Month (1-12)',
        String(request.month + 1),
        2,
        true,
      )
      const day = textField('Day', String(request.day + 1), 2, true)
      const all = [...fields, month, day]
      openPrompt(
        '',
        '',
        all.map((field) => field.wrapper),
        [
          cancelButton,
          {
            label: 'OK',
            primary: true,
            action: () =>
              respond({
                accepted: true,
                texts: fields.map((field) => field.input.value),
                month: (parseInt(month.input.value, 10) || 1) - 1,
                day: (parseInt(day.input.value, 10) || 1) - 1,
              }),
          },
        ],
      )
      break
    }
    default:
      cancel()
  }
}
