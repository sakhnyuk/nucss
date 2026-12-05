// The geometry of a text's underline from its pixels, the same in Chrome's screenshot (`paint-chrome.ts`) and in a
// native view (`bench/harness/paint.harness.tsx`, the probe's `sample`): a text of black glyphs without descenders
// over red decoration lines. Returns `[thickness, gap]`: the red rows' height in one column, and the distance from the
// lowest black pixel (the baseline) to the top of the red rows, both in the units of (x, y).

/** `at(x, y)` gives `0xAARRGGBB`; `width` × `height` the area; `step` the spacing of the samples down, `xStep` across. */
export function underline(at: (x: number, y: number) => number, width: number, height: number, step: number, xStep = Math.max(step, 1)): [number, number] {
  const red = (c: number) => (c >>> 24) > 128 && ((c >>> 16) & 0xff) > 160 && ((c >>> 8) & 0xff) < 100 && (c & 0xff) < 100
  const black = (c: number) => (c >>> 24) > 128 && ((c >>> 16) & 0xff) < 100 && ((c >>> 8) & 0xff) < 100 && (c & 0xff) < 100
  let glyphBottom = -Infinity
  let lineTop = Infinity
  let thickness = 0
  for (let x = step / 2; x < width; x += xStep) {
    let rows = 0
    for (let y = step / 2; y < height; y += step) {
      const c = at(x, y)
      if (black(c)) glyphBottom = Math.max(glyphBottom, y)
      if (red(c)) {
        lineTop = Math.min(lineTop, y)
        rows++
      }
    }
    thickness = Math.max(thickness, rows * step)
  }
  // The glyph's last row is a sample at its center: its bottom edge is half a step lower; the line's top likewise higher.
  return [thickness, Math.round((lineTop - step / 2 - (glyphBottom + step / 2)) * 4) / 4]
}

/** The height of what is drawn red in the area (the top of the highest red pixel to the bottom of the lowest). */
export function redExtent(at: (x: number, y: number) => number, width: number, height: number, step: number, xStep = Math.max(step, 1)): number {
  const red = (c: number) => (c >>> 24) > 128 && ((c >>> 16) & 0xff) > 160 && ((c >>> 8) & 0xff) < 100 && (c & 0xff) < 100
  let top = Infinity
  let bottom = -Infinity
  for (let x = step / 2; x < width; x += xStep) {
    for (let y = step / 2; y < height; y += step) {
      if (red(at(x, y))) {
        top = Math.min(top, y)
        bottom = Math.max(bottom, y)
      }
    }
  }
  return bottom < top ? 0 : bottom - top + step
}
