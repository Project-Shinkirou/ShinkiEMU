import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
const src = await readFile(new URL('core-loader.js', import.meta.url))
const { checkedQuery, checkThreadHost } = await import('data:text/javascript;base64,' + src.toString('base64'))
function run(change) {
  const memory = new WebAssembly.Memory({ initial: 1 })
  let freed = 0
  const query = (version, slot) => {
    assert.equal(version, 4)
    memory.grow(1)
    const data = new DataView(memory.buffer)
    data.setUint32(slot, 64, true)
    data.setUint32(64, 48, true)
    data.setUint32(68, 4, true)
    data.setBigUint64(72, 0x53484b4900040002n, true)
    for (let i = 80; i < 108; i += 4) data.setUint32(i, 1, true)
    change?.(data)
    return 0
  }
  try {
    assert.equal(checkedQuery({ memory, shinki_emu_query: query,
      __wbindgen_malloc: () => 8, __wbindgen_free: () => ++freed }), query)
  } finally {
    assert.equal(freed, 1)
  }
}
run()
assert.throws(() => run(d => d.setBigUint64(72, 0x53484b4900040001n, true)), /layout/)
assert.throws(() => run(d => d.setUint32(64, 40, true)), /layout/)
assert.throws(() => run(d => d.setUint32(8, 65, true)), /layout/)
assert.throws(() => run(d => d.setUint32(104, 0, true)), /Incomplete/)

checkThreadHost({})
checkThreadHost({requiresSharedMemory: false})
assert.throws(() => checkThreadHost({requiresSharedMemory: 'true'}), /Invalid/)
assert.throws(() => checkThreadHost({requiresSharedMemory: true}), /SharedArrayBuffer/)
