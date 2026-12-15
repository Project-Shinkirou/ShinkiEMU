// Only the generated Manager module imports this constructor. Some Chromium
// viewports report the host monitor's pixels instead of the emulated screen's.
// Winit expects the backing size and its pointer scale to use the same DPR.
export function ResizeObserver(callback) {
  return new globalThis.ResizeObserver((entries, observer) => {
    for (const entry of entries) {
      const physical = entry.devicePixelContentBoxSize?.[0]
      if (!physical || entry.target.id !== 'canvas') continue
      const { width, height } = entry.contentRect
      const inlineSize = Math.round(width * devicePixelRatio)
      const blockSize = Math.round(height * devicePixelRatio)
      if (
        Math.abs(physical.inlineSize - inlineSize) <= 1 &&
        Math.abs(physical.blockSize - blockSize) <= 1
      )
        continue
      Object.defineProperty(entry, 'devicePixelContentBoxSize', {
        value: [{ inlineSize, blockSize }],
      })
    }
    callback(entries, observer)
  })
}
