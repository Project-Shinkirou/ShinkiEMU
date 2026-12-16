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
export async function instantiate({ glue, wasm, adapter }) {
  const module = await loadModule(glue)
  const { shinki_emu_query: query } = await module.default({
    module_or_path: wasm,
  })
  if (typeof query !== 'function') throw Error('Missing CoreKit ABI')
  return {
    module,
    query,
    adapter: adapter ? await loadModule(adapter) : undefined,
  }
}
