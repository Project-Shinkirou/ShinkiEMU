// Only the checked wasm-bindgen glue is imported. No directory handles enter the worker.
let init, WebEngine, createRenderer, renderAudio, setAudioSampleRate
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
      WebEngine,
      createRenderer,
      renderAudio,
      setAudioSampleRate,
    } = await import(url))
  } finally {
    URL.revokeObjectURL(url)
  }
  await start(message)
}
