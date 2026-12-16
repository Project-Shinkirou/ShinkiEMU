// SPDX-License-Identifier: MPL-2.0
// Browser platform bindings adapted from xmoezzz/ethornell-rs (b1d5f3a), platform/wasm.
import { subtitle } from './services.js'
import { options, trace } from './platform.js'
import {
  sample_pad,
  game_modal,
  session_actions,
  pointer_input,
  pointer_bounds,
  backing_size,
  display_plan,
  session_menu,
  session_snapshot,
  presentation_stats,
} from './pkg/shinki_emu_manager_web.js'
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
    if (problem) {
      trace('error', problem, core.entry.plugin_id)
      throw problem
    }
  } finally {
    finished = true
    worker?.terminate()
    cleanup?.()
    cancelAnimationFrame(padFrame)
    if (audio) await audio.context.close().catch(() => {})
    if (document.fullscreenElement === document.documentElement)
      await document.exitFullscreen().catch(() => {})
    if (dialog.open) dialog.close()
    $('exit').onclick = $('full').onclick = $('pause').onclick = null
    $('perf').textContent = ''
    modalRequest = null
    game_modal('', '', '[]')
    subtitle('')
    session_actions('[]')
    region = null
    session_menu(false, '', false)
    document.body.classList.remove('menu-open')
    const effect = $('effect')
    effect.hidden = true
    effect.replaceWith(effect.cloneNode(false))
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
  const display = JSON.parse(display_plan(JSON.stringify(options)))
  if (display.scaling === 'nearest') canvas.style.imageRendering = 'pixelated'
  else canvas.style.imageRendering = ''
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
  const output = $('effect').transferControlToOffscreen()
  $('pause').onclick = () => sessionAction('menu')
  $('exit').onclick = () => sessionAction('leave')
  $('full').onclick = () =>
    sessionAction(document.fullscreenElement ? 'windowed' : 'fullscreen')
  worker.postMessage(
    {
      type: 'start',
      display,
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
      output,
      audioPort: audio?.port,
      ...size,
    },
    audio ? [offscreen, output, audio.port] : [offscreen, output],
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

function menuVisible() {
  return document.body.classList.contains('menu-open')
}
export async function sessionAction(command) {
  if (!worker || finished) return
  if (command === 'fullscreen' || command === 'windowed') {
    if (command === 'fullscreen' && !document.fullscreenElement)
      await document.documentElement.requestFullscreen()
    if (command === 'windowed' && document.fullscreenElement)
      await document.exitFullscreen()
    return
  }
  if (command === 'filters') {
    $('screen').style.imageRendering =
      options.scaling === 'nearest' ? 'pixelated' : ''
    worker.postMessage({
      type: 'display',
      plan: JSON.parse(display_plan(JSON.stringify(options))),
    })
    return
  }
  if (command === 'menu' || command === 'pause') {
    if (menuVisible() || !started || document.querySelector('dialog[open]'))
      return
    document.body.classList.add('menu-open')
    $('canvas').hidden = false
    $('canvas').focus()
    worker.postMessage({ type: 'menu' })
    if (audio) audio.context.suspend()
    session_menu(true, document.title, !!document.fullscreenElement)
    return
  }
  if (menuVisible()) {
    session_menu(false, '', !!document.fullscreenElement)
    document.body.classList.remove('menu-open')
    $('canvas').hidden = true
    $('screen').focus()
    worker.postMessage({ type: 'pause', mask: document.hidden ? 1 : 0 })
    if (audio && !document.hidden) audio.context.resume()
  }
  if (command === 'leave') worker.postMessage({ type: 'close' })
}
function onWorkerMessage(event) {
  const message = event.data
  switch (message.type) {
    case 'menu':
      if (menuVisible())
        session_snapshot(message.width, message.height, message.data)
      break
    case 'effect':
      $('effect').hidden = !message.active
      if (message.error) {
        trace('error', message.error)
        status(message.error)
      }
      break
    case 'performance':
      presentation_stats(
        message.width,
        message.height,
        message.fps,
        message.displayed,
        !!document.fullscreenElement,
      )
      $('perf').textContent = options.performance
        ? message.width +
          ' × ' +
          message.height +
          ' · ' +
          message.displayed +
          ' FPS'
        : ''
      break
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
    case 'action-error':
      status(message.message)
      break
    case 'actions':
      session_actions(JSON.stringify(message.actions))
      break
    case 'dialogue':
      subtitle(message.text)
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
  if (menuVisible()) return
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
  const route = (e, control = '', pressed = false, value = 0) => {
    if (menuVisible() || document.querySelector('dialog[open]')) return
    const box = canvas.getBoundingClientRect()
    if (!box.width || !box.height) return
    if (
      !region ||
      region.width !== box.width ||
      region.height !== box.height ||
      region.left !== box.left ||
      region.top !== box.top
    )
      pointer_bounds(box.left, box.top, box.width, box.height)
    const rect = region ?? box
    pointer_input(
      control,
      ((e.clientX - rect.left) * size.width) / rect.width,
      ((e.clientY - rect.top) * size.height) / rect.height,
      pressed,
      value,
    )
  }
  const button = (e) =>
    e.button === 0
      ? 'pointer.primary'
      : e.button === 2
        ? 'pointer.secondary'
        : null
  canvas.addEventListener('pointermove', (e) => route(e))
  canvas.addEventListener('pointerdown', (e) => {
    if (!button(e)) return
    canvas.setPointerCapture(e.pointerId)
    route(e, button(e), true, 1)
  })
  canvas.addEventListener('pointerup', (e) => {
    if (button(e)) route(e, button(e))
  })
  canvas.addEventListener('pointercancel', (e) => route(e, 'pointer.cancel'))
  canvas.addEventListener('contextmenu', (e) => e.preventDefault())
  canvas.addEventListener(
    'wheel',
    (e) => {
      e.preventDefault()
      if (e.deltaY) route(e, 'wheel', false, e.deltaY < 0 ? 1 : -1)
    },
    { passive: false },
  )
  // Keys use Windows virtual-key codes, which keyCode still reports.
  const key = (kind) => (event) => {
    if (
      menuVisible() ||
      document.querySelector('dialog[open]') ||
      event.metaKey ||
      !event.keyCode
    )
      return
    if (event.code === 'F10') {
      event.preventDefault()
      if (kind === KEY_DOWN && !event.repeat) sessionAction('menu')
      return
    }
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
      if (menuVisible()) return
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
let modalRequest = null,
  pointX = 0,
  pointY = 0,
  region = null
function confirmPrompt({ id, code, text }) {
  modalRequest = { id, code }
  document.body.classList.add('menu-open')
  $('canvas').hidden = false
  $('canvas').focus()
  game_modal(
    document.title,
    text,
    JSON.stringify(code === 0 ? ['OK'] : ['No', 'Yes']),
  )
}

export function sessionInput(type, data) {
  if (!worker || finished) return
  if (type === 'modal' && modalRequest) {
    const response = JSON.parse(data)
    const { id, code } = modalRequest
    if (!response && code === 0) return
    modalRequest = null
    game_modal('', '', '[]')
    sessionAction('resume')
    worker.postMessage({
      type: 'answer',
      id,
      result: code === 0 ? 1 : (response?.[0] ?? 0),
    })
  } else if (type === 'engine-action') {
    worker.postMessage({ type: 'control', id: Number(data) })
  } else if (type === 'pointer-region') {
    const [x, y, w, h] = JSON.parse(data)
    if (w > 0 && h > 0) region = { left: x, top: y, width: w, height: h }
  } else if (type === 'game-input' && !menuVisible()) {
    const [control, pressed, value] = JSON.parse(data)
    if (control === 'pointer.x') pointX = value
    if (control === 'pointer.y') {
      pointY = value
      send(MOVE, pointX, pointY)
    }
    if (control === 'pointer.cancel') send(CANCEL, pointX, pointY)
    if (control === 'wheel') send(WHEEL, pointX, pointY, 0, value)
    if (control === 'pointer.primary' || control === 'pointer.secondary')
      send(
        pressed ? DOWN : UP,
        pointX,
        pointY,
        control === 'pointer.primary' ? LEFT : RIGHT,
      )
  }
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
