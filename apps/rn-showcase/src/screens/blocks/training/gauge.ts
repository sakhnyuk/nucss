// The gauge's geometry: a ring's arc runs 270° clockwise from 225° (the lower left), and a cap is a disc as wide as
// the ring, centered on the ring's middle line.

/** A ring's width (px) and where its arc starts, in degrees clockwise from the top. */
export const WIDTH = 20
export const START = 225

/** The top left of a cap at `turn` (0 to 1) of the arc on a ring of radius `r`, in the ring box's px. */
export function cap(r: number, turn: number): { left: number; top: number } {
  const a = ((START + turn * 270) * Math.PI) / 180
  const d = r - WIDTH / 2
  return { left: r + d * Math.sin(a) - WIDTH / 2, top: r - d * Math.cos(a) - WIDTH / 2 }
}
