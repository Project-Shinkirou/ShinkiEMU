// SPDX-License-Identifier: MIT OR Apache-2.0
export async function open(module, query, host) {
  const bytes = new Uint8Array(12)
  if (host.readAt(host.paths.indexOf('tilefix.dat'), 0, bytes) !== 12)
    throw Error('invalid tile')
  const tile = new module.TileSession(bytes)
  const view = new DataView(bytes.buffer)
  const width = view.getUint16(5, true),
    height = view.getUint16(7, true)
  const surface = new OffscreenCanvas(width, height)
  const ctx = host.canvas.getContext('2d')
  let dirty = true,
    closed = false,
    paused = false
  return {
    step() {
      if (!dirty || paused) return
      const frame = new ImageData(
        new Uint8ClampedArray(tile.pixels()),
        width,
        height,
      )
      surface.getContext('2d').putImageData(frame, 0, 0)
      ctx.imageSmoothingEnabled = false
      ctx.drawImage(surface, 0, 0, host.canvas.width, host.canvas.height)
      dirty = false
    },
    pollEvent() {
      return closed ? { kind: 3, free() {} } : null
    },
    input(kind, x, y, code) {
      if (kind === 2 || (kind === 4 && code === 32)) {
        tile.flip()
        dirty = true
      }
    },
    resize() {
      dirty = true
    },
    pause(mask) {
      paused = !!mask
    },
    snapshot() {
      return tile.pixels()
    },
    requestClose() {
      closed = true
    },
    free() {
      tile.free()
    },
  }
}
