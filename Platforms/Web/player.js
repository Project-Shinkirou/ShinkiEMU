// SPDX-License-Identifier: MPL-2.0
// Browser platform bindings adapted from xmoezzz/ethornell-rs (b1d5f3a), platform/wasm.
const $ = (id) => document.getElementById(id)
let worker,
  audio,
  queue = Promise.resolve(),
  error,
  onClosed
function status(text) {
  $('status').textContent = text
}
function fail(message) {
  status(String(message))
  audio?.context.close()
  worker?.terminate()
  $('stage').hidden = true
  $('canvas').hidden = false
  $('status').onclick = () => location.reload()
}
async function finish() {
  await onClosed()
  await queue
  if (error) fail(error)
  else location.reload()
}
export async function play(core, entries, storage, font, settings, closed) {
  onClosed = closed
  audio = await startAudio(settings)
  $('stage').hidden = false
  $('canvas').hidden = true
  const canvas = $('screen')
  const size = backingSize(canvas)
  const offscreen = canvas.transferControlToOffscreen()
  worker = new Worker('worker.js', { type: 'module' })
  worker.onerror = (e) => fail(e.message)
  worker.onmessage = (e) => {
    if (e.data.type === 'persist') {
      const { path, bytes } = e.data
      queue = queue
        .then(() => storage.persist(path, bytes))
        .catch((reason) => {
          error = reason
          status('Save sync failed · ' + reason)
        })
    } else if (e.data.type === 'error') fail(e.data.message)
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
  attachInput(canvas, size)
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
  await context.audioWorklet.addModule('audio-worklet.js')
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
  return {
    width: Math.max(1, Math.round(canvas.clientWidth * scale)),
    height: Math.max(1, Math.round(canvas.clientHeight * scale)),
  }
}

function onWorkerMessage(event) {
  const message = event.data
  switch (message.type) {
    case 'started':
      status('')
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
      fail(message.message)
      break
  }
}

// --- Input ---------------------------------------------------------------

function send(kind, x = 0, y = 0, code = 0, value = 0) {
  worker.postMessage({ type: 'input', kind, x, y, code, value })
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
  window.addEventListener('keydown', key(KEY_DOWN))
  window.addEventListener('keyup', key(KEY_UP))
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
  new ResizeObserver(resize).observe(canvas)
  window.addEventListener('resize', resize)
  function watchScale() {
    matchMedia(
      '(resolution: ' + window.devicePixelRatio + 'dppx)',
    ).addEventListener(
      'change',
      () => {
        resize()
        watchScale()
      },
      { once: true },
    )
  }
  watchScale()
  document.addEventListener('visibilitychange', () => {
    worker.postMessage({ type: 'pause', mask: document.hidden ? 1 : 0 })
    if (audio)
      document.hidden ? audio.context.suspend() : audio.context.resume()
  })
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
