// SPDX-License-Identifier: MPL-2.0
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { runInNewContext } from 'node:vm'

const scope = 'https://example.org/shinkiemu/manager/stable/'
let handle
let network = { status: 200, type: 'basic', headers: { 'Content-Type': 'text/html' }, body: 'ok' }
runInNewContext(await readFile(new URL('./isolate.js', import.meta.url), 'utf8'), {
  URL, Headers, Response, fetch: async () => network,
  self: { registration: { scope }, addEventListener(name, cb) {
    assert.equal(name, 'fetch')
    handle = cb
  } },
})
function request(path, destination = 'document', method = 'GET') {
  let response
  handle({
    request: { url: new URL(path, scope).href, mode: destination === 'document' ? 'navigate' : 'cors',
      method, destination },
    respondWith(value) { response = value },
  })
  return response
}
for (const path of ['../old/', '/data/shinkiemu/v3/', 'https://elsewhere.test/', '?isolation=off', 'other.html'])
  assert.equal(request(path), undefined)
assert.equal(request('', 'document', 'POST'), undefined)
assert.equal(request('catalog.js', 'script'), undefined)
assert.equal(request('core.wasm', ''), undefined)
assert.equal(request('/worker.js', 'worker'), undefined)
const page = await request('index.html')
assert.equal(page.headers.get('Cross-Origin-Opener-Policy'), 'same-origin')
assert.equal(page.headers.get('Cross-Origin-Embedder-Policy'), 'credentialless')
assert.equal(page.headers.get('Content-Type'), 'text/html')
assert.equal(await page.text(), 'ok')
const worker = await request('worker.js', 'worker')
assert.equal(worker.headers.get('Cross-Origin-Embedder-Policy'), 'credentialless')
assert.equal(worker.headers.get('Cross-Origin-Opener-Policy'), null)
network = { status: 404, type: 'basic' }
assert.equal(await request(''), network)
network = { status: 200, type: 'opaque' }
assert.equal(await request(''), network)
