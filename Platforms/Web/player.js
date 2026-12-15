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
export async function play(core, entries, storage, font, closed) {
  onClosed = closed
  audio = await startAudio()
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
      gbk: $('gbk').checked,
      silent: !audio,
      hidpiText: true,
      sampleRate: audio?.context.sampleRate,
      canvas: offscreen,
      audioPort: audio?.port,
      ...size,
    },
    audio ? [offscreen, audio.port] : [offscreen],
  )
  attachInput(canvas)
  canvas.focus()
}
