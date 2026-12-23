// SPDX-License-Identifier: MPL-2.0
// Browser platform bindings adapted from xmoezzz/ethornell-rs (b1d5f3a), platform/wasm.
import { launchExtensions, actionNames, invokeAction } from './extensions.js'
let directPad=false, stickContact=null
const axes=[0,0,0,0]
let extensionSession
import { subtitle, translateText, presentView, resetCaptions } from './services.js'
import { options, trace } from './platform.js'
import {
  sample_pad,
  overlay_edit,
  input_rule,
  overlay_contact,
  clear_contacts,
  virtual_edge,
  reset_virtual_keys,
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
  extensionSession?.abort()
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
    await audio?.close()
    if (document.fullscreenElement === document.documentElement)
      await document.exitFullscreen().catch(() => {})
    if (dialog.open) dialog.close()
    $('exit').onclick = $('full').onclick = $('pause').onclick = null
    $('perf').textContent = ''
    modalRequest = null
    game_modal('', '', '[]')
    resetCaptions()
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
  if (core.portable && (!audio?.port || audio.context.sampleRate !== 48000))
    throw Error('This core requires 48 kHz AudioWorklet. Enable audio or use a compatible device.')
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
      const receipt = e.ports[0]
      queue = queue
        .then(() => storage.persist(path, bytes))
        .then(() => receipt?.postMessage(true))
        .catch((reason) => {
          receipt?.postMessage(false)
          error = reason
          status('Save sync failed · ' + reason)
        })
        .finally(() => receipt?.close())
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
      fileCommit: 1,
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
  let context
  try {
    context = new AudioContext({ sampleRate: 48000 })
  } catch (error) {
    if (error.name !== 'NotSupportedError') throw error
    // Legacy cores can render at the device rate. Worker checks the actual rate.
    context = new AudioContext()
  }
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
  // Bind pending operations to this context even after the next game opens.
  let closing = false
  const session = {
    context,
    port: channel.port2,
    async setPaused(paused) {
      if (closing || finished || audio !== session) return
      try {
        if (paused) await context.suspend()
        else await context.resume()
      } catch (reason) {
        // Closing this context can reject an outstanding resume.
        if (
          closing &&
          context.state === 'closed' &&
          reason instanceof DOMException &&
          reason.name === 'InvalidStateError'
        ) return
        reportError(reason)
      }
    },
    async close() {
      if (closing) return
      closing = true
      try {
        await context.close()
      } catch (reason) {
        reportError(reason)
      }
    },
  }
  return session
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
    releaseKeys()
    document.body.classList.add('menu-open')
    $('canvas').hidden = false
    $('canvas').focus()
    worker.postMessage({ type: 'menu' })
    audio?.setPaused(true)
    session_menu(true, document.title, !!document.fullscreenElement)
    return
  }
  if (menuVisible()) {
    session_menu(false, '', !!document.fullscreenElement)
    document.body.classList.remove('menu-open')
    $('canvas').hidden = true
    $('screen').focus()
    worker.postMessage({ type: 'pause', mask: document.hidden ? 1 : 0 })
    if (command !== 'leave' && !document.hidden) audio?.setPaused(false)
  }
  if (command === 'leave') worker.postMessage({ type: 'close' })
}
function onWorkerMessage(event) {
  const message = event.data
  switch (message.type) {
    case 'async-text': {
      const port=event.ports[0]
      if (port) translateText(message.batch)
        .then(value=>port.postMessage(value??null),()=>port.postMessage(null))
        .finally(()=>port.close())
      break
    }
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
      directPad=!!message.gamepad
      axes.fill(0)
      extensionSession = new AbortController()
      launchExtensions(worker, message.methods, extensionSession.signal).catch(e=>trace('error',String(e)))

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
    case 'caption-view':
      presentView(message).catch(e=>trace('error',String(e)))
      break
    case 'caption':
      subtitle(message.text, Boolean(message.draft))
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
  const events = JSON.parse(sample_pad(buttons, pad?.axes[0] ?? 0, pad?.axes[1] ?? 0,directPad) ?? 'null')
  if (events?.raw) {
    for (const [button,pressed] of events.raw) send(8,Number(pressed),0,button)
    for(let i=0;i<4;i++){
      if(i<2 && stickContact!==null)continue
      const value=pad?.axes[i]??0
      if(value!==axes[i])send(8,axes[i]=value,0,16+i)
    }
  } else if (events)
    for (const [key, pressed, button] of events) {
      mappedKey('pad:'+(button ?? key), vk(key), pressed)
    }
}
const vk = key => virtualKeys[key] ??
  (/^[a-z]$/.test(key) ? key.toUpperCase().charCodeAt(0)
    : /^f(1[0-2]|[1-9])$/.test(key) ? 111 + Number(key.slice(1)) : 0)
function mappedKey(source, code, pressed) {
  if (!code && pressed) return
  const edge=virtual_edge(source,code,pressed)
  if (edge) send(pressed?KEY_DOWN:KEY_UP,0,0,edge)
}
function releaseKeys() {
  for (const code of reset_virtual_keys()) send(KEY_UP,0,0,code)
}
function attachOverlay(signal) {
  const layer=$('touch-layer')
  let selected=-1, editing=false, layout=JSON.parse(overlay_edit(-1,'orientation',layer.clientWidth,layer.clientHeight))
  const contacts=new Map()
  function routeContact(e, index, phase) {
    const box=e.target.getBoundingClientRect()
    const result=overlay_contact(index,e.pointerId,phase,e.clientX-box.left,e.clientY-box.top)
    if (!result) return
    const [op,a,b]=JSON.parse(result)
    if (op==='menu') sessionAction('menu')
    if(op==='key' && a.startsWith('action.')) {
      if(b) invokeAction(a).catch(error=>trace('error',String(error)))
      return
    }
    if (op==='key') mappedKey('touch:'+e.pointerId,vk(a),b)
    if (op==='axis' && directPad) {
      if(phase>=2)stopStick()
      else {
        stickContact=e.pointerId
        send(8,a,0,16)
        send(8,b,0,17)
      }
    }
  }
  function stopStick(){
    if(stickContact===null)return
    stickContact=null
    axes[0]=axes[1]=0
    if(worker&&!finished){send(8,0,0,16);send(8,0,0,17)}
  }
  function release(){
    clear_contacts()
    stopStick()
    for(const id of contacts.keys()) mappedKey('touch:'+id,0,false)
    contacts.clear()
  }
  function position(el,k){
    Object.assign(el.style,{width:k.size+'px',height:k.size+'px',opacity:k.opacity,
      left:'calc('+k.x*100+'% - '+k.x*k.size+'px)',top:'calc('+k.y*100+'% - '+k.y*k.size+'px)'})
  }
  function draw(){
    release()
    layer.replaceChildren()
    layer.classList.toggle('editing',editing)
    $('layout').textContent=editing?'✓':'XY'
    for(const [index,k] of layout.entries()){
      const el=document.createElement('button')
      el.className='virtual'
      el.textContent=k.label
      if (k.command==='stick.left') el.style.fontSize=Math.round(k.size/2)+'px'
      el.dataset.index=index
      el.classList.toggle('selected',editing&&selected===index)
      position(el,k)
      layer.append(el)
    }
    if(!editing)return
    const tools=document.createElement('div')
    tools.className='tools'
    for(const [label,op] of [['+','add'],['↻','next'],['±','size'],['◐','opacity'],['◎','stick'],['↑','gesture'],['−','delete']]){
      const el=document.createElement('button')
      el.textContent=label
      el.onclick=()=>{
        const add=op==='add'||op==='gesture'||op==='stick'
        layout=JSON.parse(overlay_edit(selected,op,0,0))
        if(add)selected=layout.length-1
        if(op==='delete')selected=-1
        draw()
      }
      tools.append(el)
    }
    layer.append(tools)
  }
  $('layout').addEventListener('click',async ()=>{
    if(!editing) {
      const actions=await actionNames()
      if(signal.aborted)return
      overlay_edit(-1,'actions:'+actions.join(','),0,0)
    }
    if (editing) overlay_edit(-1,'save',0,0)
    editing=!editing
    draw()
  },{signal})
  layer.addEventListener('pointerdown',e=>{
    const el=e.target.closest('.virtual')
    if(!el||e.button!==0||menuVisible())return
    e.preventDefault()
    const index=Number(el.dataset.index)
    el.setPointerCapture(e.pointerId)
    contacts.set(e.pointerId,{index})
    if(editing){
      selected=index
      layer.querySelector('.selected')?.classList.remove('selected')
      el.classList.add('selected')
    }else routeContact(e,index,0)
  },{signal})
  layer.addEventListener('pointermove',e=>{
    const contact=contacts.get(e.pointerId)
    if(!contact)return
    if(!editing){routeContact(e,contact.index,1);return}
    const {index}=contact,box=layer.getBoundingClientRect(),size=layout[index].size
    layout=JSON.parse(overlay_edit(index,'move',
      (e.clientX-box.left-size/2)/Math.max(1,box.width-size),
      (e.clientY-box.top-size/2)/Math.max(1,box.height-size)))
    position(e.target,layout[index])
  },{signal})
  for(const type of ['pointerup','pointercancel','lostpointercapture']){
    layer.addEventListener(type,e=>{
      const contact=contacts.get(e.pointerId)
      if(!contact)return
      contacts.delete(e.pointerId)
      if (!editing) routeContact(e,contact.index,type==='pointerup'?2:3)
    },{signal})
  }
  window.addEventListener('blur',()=>{release();releaseKeys()},{signal})
  const resize = new ResizeObserver(()=>{
    if(!layer.clientWidth||!layer.clientHeight)return
    releaseKeys()
    layout=JSON.parse(overlay_edit(-1,'orientation',layer.clientWidth,layer.clientHeight))
    selected=-1
    draw()
  })
  resize.observe(layer)
  signal.addEventListener('abort',()=>resize.disconnect(),{once:true})
  signal.addEventListener('abort',()=>{if(editing)overlay_edit(-1,'save',0,0); release();reset_virtual_keys();layer.replaceChildren();layer.classList.remove('editing')})
  draw()
}
function attachInput(canvas, size) {
  const sessionAudio = audio
  const route = (e, control = '', pressed = false, value = 0) => {
    if (menuVisible() || document.querySelector('dialog[open]')) return
    const target = control && input_rule(control)
    if (target) {
      mappedKey('mouse:'+control,vk(target),pressed)
      return
    }
    if (control==='pointer.cancel') {
      for (const source of ['pointer.primary','pointer.secondary','pointer.middle'])
        mappedKey('mouse:'+source,0,false)
    }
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
        : e.button===1 && input_rule('pointer.middle') ? 'pointer.middle' : null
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
    const source=event.code.replace(/^Key([A-Z])$/,'$1').replace(/^Arrow/,'arrow_').toLowerCase()
    const remap=input_rule('key.'+source)
    mappedKey('keyboard:'+event.code,remap?vk(remap):event.keyCode,kind===KEY_DOWN)
  }
  const controller = new AbortController()
  const { signal } = controller
  attachOverlay(signal)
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
      if (finished || audio !== sessionAudio || menuVisible()) return
      worker.postMessage({ type: 'pause', mask: document.hidden ? 1 : 0 })
      sessionAudio?.setPaused(document.hidden)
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
    if (vk(control)) mappedKey('virtual:'+control,vk(control),pressed)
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
