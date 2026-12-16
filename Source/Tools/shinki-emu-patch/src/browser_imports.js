// Emscripten library, linked only into the patch worker. The synchronous
// import returns the byte count first so Rust can allocate the exact result.
addToLibrary({
  shinki_transform(op, opLen, input, len, params, paramsLen) {
    const apply = Module['shinkiTransform']
    if (!apply) return -1
    try {
      const name = new TextDecoder().decode(HEAPU8.subarray(op, op + opLen))
      const bytes = apply(name, HEAPU8.subarray(input, input + len),
                         HEAPU8.subarray(params, params + paramsLen))
      if (!(bytes instanceof Uint8Array) || bytes.length > 67108864) return -2
      Module['shinkiOutput'] = bytes
      return bytes.length
    } catch {
      return -2
    }
  },
  shinki_result(out, len) {
    const bytes = Module['shinkiOutput']
    Module['shinkiOutput'] = null
    if (!bytes || bytes.length !== len) return -1
    HEAPU8.set(bytes, out)
    return 0
  },
})
