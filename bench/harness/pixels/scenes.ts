// Shared by the device renderer and Chrome. Both lay out the same tree from scenes.css.
export const port = 18763
export const width = 288
export const height = 128
export interface Box {
  name: string
  children?: Box[]
}
export interface Scene {
  id: string
  kind: 'flat' | 'smooth' | 'blur'
  boxes: Box[]
}
export const scenes: Scene[] = [
  { id: 'overlap', kind: 'flat', boxes: [
    { name: 'clip', children: [{ name: 'overflow' }] },
    { name: 'front' },
  ] },
  { id: 'angle', kind: 'smooth', boxes: [{ name: 'wide' }] },
  { id: 'periods', kind: 'flat', boxes: [{ name: 'strip-clip', children: [{ name: 'stripes' }] }] },
  { id: 'corners', kind: 'flat', boxes: [{ name: 'round', children: [{ name: 'fill' }] }] },
  { id: 'shadow', kind: 'blur', boxes: [{ name: 'shadow' }] },
]
// Background, clipped child, covering sibling and clipped-out part of the child.
export const samples = [[16, 16], [104, 56], [152, 64], [72, 104]] as const
