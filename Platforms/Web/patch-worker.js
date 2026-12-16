// This worker only sees immutable input files. The host publishes its output
// after the regular patch VM has successfully verified the complete receipt.
import ShinkiPatch from './shinki-patch-worker.js'
import { instantiate } from './core-loader.js'
self.onmessage = async ({ data }) => {
  try {
    const mod = await ShinkiPatch({
      print: (line) => {
        try {
          self.postMessage({ progress: JSON.parse(line) })
        } catch {}
      },
    })
    if (data.core) {
      const { module, query } = await instantiate(data.core)
      const extension = new module.CoreKitPatch(query)
      mod.shinkiTransform = extension.transform.bind(extension)
    }
    const { FS, WORKERFS } = mod
    for (const root of ['game', 'patch', 'scripts', 'downloads']) {
      FS.mkdir('/' + root)
      const files = data[root] ?? []
      if (files.length) {
        const blobs = files.map(({ path, file }) => {
          if (
            path
              .split('/')
              .some(
                (v) =>
                  !v ||
                  v === '.' ||
                  v === '..' ||
                  v.includes('\\') ||
                  v.includes(':') ||
                  v.includes('\0'),
              )
          )
            throw Error('Invalid input')
          return { name: path, data: file }
        })
        FS.mount(WORKERFS, { blobs }, '/' + root)
      }
    }
    FS.mkdir('/out')
    FS.writeFile('/plan.json', JSON.stringify(data.plan))
    const code = mod.callMain([])
    if (code) throw Error('Patch VM ' + code)
    const result = JSON.parse(FS.readFile('/result.json', { encoding: 'utf8' }))
    if (result.error) throw Error(result.error)
    const receipt = 'shinki-patch-result.json'
    const manifest = JSON.parse(
      FS.readFile('/out/' + receipt, { encoding: 'utf8' }),
    )
    const files = [...manifest.outputs, { path: receipt }].map((row) => {
      const source = result.copies['/out/' + row.path]
      if (source) return { ...row, source }
      return { ...row, bytes: FS.readFile('/out/' + row.path) }
    })
    delete result.copies
    self.postMessage(
      { files, result },
      files.filter((row) => row.bytes).map((row) => row.bytes.buffer),
    )
  } catch (e) {
    self.postMessage({ error: String(e) })
  }
}
