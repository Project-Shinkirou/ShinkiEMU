import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { runInNewContext } from 'node:vm'

function output() {
  let Output
  runInNewContext(readFileSync(new URL('./audio-worklet.js', import.meta.url), 'utf8'), {
    AudioWorkletProcessor: class { port = {} },
    registerProcessor(name, ctor) {
      assert.equal(name, 'shinki-output')
      Output = ctor
    },
  })
  const processor = new Output()
  const progress = []
  const port = { postMessage(data) {
    if (data.type === 'played') progress.push([data.epoch, data.played])
  } }
  processor.port.onmessage({ data: { port } })
  return {
    progress,
    push(data) { port.onmessage({ data }) },
    read(n) {
      const channels = [new Float32Array(n), new Float32Array(n)]
      processor.process([], [channels])
      return channels
    },
  }
}

test('receipts follow consumed frames, excluding starvation and padded tails', () => {
  const out = output()
  out.read(128)
  out.push({ chunk: new Float32Array(4096), frames: 131, epoch: 4 })
  assert.deepEqual(out.progress, [])
  out.read(128)
  assert.deepEqual(out.progress, [[4, 128]])
  out.read(1920)
  out.read(128)
  out.push({ chunk: new Float32Array(256), frames: 0, epoch: 4 })
  out.read(128)
  out.push({ chunk: new Float32Array(256), frames: 1, epoch: 4 })
  out.read(128)
  out.push({ chunk: new Float32Array(256), frames: 2, epoch: 5 })
  out.read(128)
  assert.deepEqual(out.progress, [[4, 128], [4, 131], [4, 132], [5, 2]])
})

test('legacy stereo buffers and underflow do not generate receipts', () => {
  const out = output()
  out.push(Float32Array.of(.5, -.5, .25, -.25))
  const [left, right] = out.read(3)
  assert.deepEqual([...left], [.5, .25, 0])
  assert.deepEqual([...right], [-.5, -.25, 0])
  assert.deepEqual(out.progress, [])
})
