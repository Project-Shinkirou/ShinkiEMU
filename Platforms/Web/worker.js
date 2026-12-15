// Only the checked wasm-bindgen glue is imported. No directory handles enter the worker.
let init, CoreKitSession, createRenderer, renderAudio, setAudioSampleRate
globalThis.ethornellSaveUserFile = (path, bytes) =>
  postMessage({ type: 'persist', path, bytes: bytes.slice() })
globalThis.ethornellRemoveUserFile = (path) =>
  postMessage({ type: 'persist', path, bytes: null })
async function load(message) {
  const url = URL.createObjectURL(
    new Blob([message.glue], { type: 'text/javascript' }),
  )
  try {
    ;({
      default: init,
      CoreKitSession,
      createRenderer,
      renderAudio,
      setAudioSampleRate,
    } = await import(url))
  } finally {
    URL.revokeObjectURL(url)
  }
  await start(message)
}

let capture = false
globalThis.shinkiReadSurface = () => {
  const copy = new OffscreenCanvas(canvas.width, canvas.height)
  const ctx = copy.getContext('2d')
  ctx.drawImage(canvas, 0, 0)
  return new Uint8Array(
    ctx.getImageData(0, 0, canvas.width, canvas.height).data.buffer,
  )
}
