// The board starts at the origin. Snap each edge to a physical pixel before taking
// the difference for a size. Rounding the width alone loses a pixel on some displays.
export const points = (values: number[]) => values.map((value) => Math.round(value * 100) / 100)

export function expected(x: number, y: number, width: number, height: number) {
  const scale = Number('__DPI__') / 160
  const snap = (value: number) => Math.round(value * scale) / scale
  return points([snap(x), snap(y), snap(x + width) - snap(x), snap(y + height) - snap(y)])
}
