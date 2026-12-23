// Instantiated only in the owning Worker. Package integrity and target
// checks run in Manager before either worker receives the package bytes.
async function loadModule(bytes) {
  const url = URL.createObjectURL(
    new Blob([bytes], { type: 'text/javascript' }),
  )
  try {
    return await import(url)
  } finally {
    URL.revokeObjectURL(url)
  }
}
export function checkThreadHost(spec) {
  if (spec?.requiresSharedMemory === undefined || spec.requiresSharedMemory === false) return
  if (spec.requiresSharedMemory !== true) throw Error('Invalid requiresSharedMemory')
  if (!globalThis.crossOriginIsolated || typeof SharedArrayBuffer !== 'function')
    throw Error('This core requires cross-origin isolation and SharedArrayBuffer. Open the stable Manager in a top-level tab with service workers enabled.')
}
export async function instantiate({ glue, wasm, adapter, spec }) {
  checkThreadHost(spec)
  const module = await loadModule(glue)
  const api = await module.default({
    module_or_path: wasm,
  })
  const query = checkedQuery(api)
  return {
    module,
    query,
    adapter: adapter ? await loadModule(adapter) : undefined,
  }
}

// Wasm32 CoreApi has an 8-byte header, a u64 layout, seven non-null
// function indices and four bytes of trailing alignment. Never cache a
// DataView across a guest call, which may grow the instance memory.
export function checkedQuery(api) {
  const { memory, shinki_emu_query: query, __wbindgen_malloc: alloc,
    __wbindgen_free: free } = api
  if (!(memory instanceof WebAssembly.Memory) ||
      [query, alloc, free].some(fn => typeof fn !== 'function'))
    throw Error('Missing CoreKit ABI')
  const slot = alloc(4, 4) >>> 0
  if (!slot || slot % 4 || slot + 4 > memory.buffer.byteLength)
    throw Error('Invalid CoreKit query slot')
  try {
    new DataView(memory.buffer).setUint32(slot, 0, true)
    if (query(4, slot) !== 0) throw Error('Unsupported CoreKit ABI')
    const view = new DataView(memory.buffer)
    const table = view.getUint32(slot, true)
    if (!table || table % 8 || table + 48 > view.byteLength ||
        view.getUint32(table, true) < 48 ||
        table + view.getUint32(table, true) > view.byteLength ||
        view.getUint32(table + 4, true) !== 4 ||
        view.getBigUint64(table + 8, true) !== 0x53484b4900040002n)
      throw Error('Incompatible CoreKit layout')
    for (let offset = 16; offset < 44; offset += 4)
      if (!view.getUint32(table + offset, true))
        throw Error('Incomplete CoreKit table')
    return query
  } finally {
    free(slot, 4, 4)
  }
}
