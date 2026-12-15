// The Manager asks for a single directory at a time. File objects are
// borrowed only for the current candidate, including its look-ahead reads.
import init, { detect, scan_library } from './pkg/shinki_emu_manager_web.js'

const reader = new FileReaderSync()
let files = []
let pending,
  unreadable = 0
self.shinkiResetFiles = () => {
  files = []
}
self.shinkiProgress = (checked, found) =>
  self.postMessage({ progress: { checked, found } })
self.shinkiReadAt = (index, offset, dest) => {
  const bytes = reader.readAsArrayBuffer(
    files[index].slice(offset, offset + dest.length),
  )
  dest.set(new Uint8Array(bytes))
  return bytes.byteLength
}
self.shinkiList = async (path) => {
  const rows = await new Promise((resolve, reject) => {
    pending = { resolve, reject }
    self.postMessage({ directory: path })
  })
  unreadable += rows.filter(([, file]) => file === false).length
  return JSON.stringify(
    rows
      .filter(([, file]) => file !== false)
      .map(([name, file]) => [
        name,
        file ? [files.push(file) - 1, file.size] : null,
      ]),
  )
}
self.onmessage = async ({ data }) => {
  if (pending) {
    const request = pending
    pending = null
    if (data.error) request.reject(Error(data.error))
    else request.resolve(data.rows)
    return
  }
  try {
    await init({ module_or_path: data.runtime })
    const result = await (data.scan
      ? scan_library(
          JSON.stringify(data.known),
          data.depth,
          JSON.stringify(data.excluded),
        )
      : detect())
    const parsed = JSON.parse(result)
    if (data.scan) parsed.errors += unreadable
    self.postMessage({ result: parsed })
  } catch (e) {
    self.postMessage({ error: String(e) })
  }
}
