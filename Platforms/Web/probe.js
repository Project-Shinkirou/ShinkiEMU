import init, { detect } from './pkg/shinki_emu_manager_web.js'
self.onmessage = async ({ data }) => {
  try {
    const reader = new FileReaderSync()
    self.shinkiReadAt = (index, offset, dest) => {
      const bytes = reader.readAsArrayBuffer(
        data[index].file.slice(offset, offset + dest.length),
      )
      dest.set(new Uint8Array(bytes))
      return bytes.byteLength
    }
    await init()
    const listing = data.map(({ path, file }) => [path, file.size])
    self.postMessage({ hits: JSON.parse(detect(JSON.stringify(listing))) })
  } catch (e) {
    self.postMessage({ error: String(e) })
  }
}
