// The engine's side of the hit points (`CssScenario.hits`): where a press lands in the app, modelled from what the
// engine gives the painters — each node's frame, its rank among its siblings (`-nuc-stack`) and how it takes
// presses (`-nuc-hit`) — as UIKit and Android's touch dispatch use them:
//
//   - a view is tested only where its parent's box contains the point: a part of a child outside its parent's box
//     takes no press (UIKit's `hitTest` and Android's dispatch both test the parent first);
//   - children are tested top first: by their ranks where the parent's children have them, else last child first;
//   - the first child that takes the point wins; else the view itself, unless `-nuc-hit` says it is no target.
//
// It is a model, not the platforms: the apps' own probe (packages/bench) hit-tests real views.
import type { FlatNode, Frame } from './types'

/** Each node's styles after every paint record (paint-dump.ts's JSON). */
export type PaintedStyles = Record<string, Record<string, number | Record<string, unknown>>>

const int = (v: unknown): number | undefined =>
  typeof v === 'object' && v !== null && typeof (v as { int?: unknown }).int === 'number' ? (v as { int: number }).int : undefined

/** The id of the node a press at each point lands on (`null`: outside the root). */
export function engineHits(nodes: FlatNode[], frames: Record<string, Frame>, paint: PaintedStyles, points: [number, number][]): (string | null)[] {
  const kids = new Map<string, string[]>()
  for (const n of nodes) if (n.parent !== null) kids.set(n.parent, [...(kids.get(n.parent) ?? []), n.id])
  const rank = (id: string) => int(paint[id]?.['-nuc-stack'])
  const hitBits = (id: string) => int(paint[id]?.['-nuc-hit']) ?? 0
  const test = (id: string, ox: number, oy: number, x: number, y: number): string | null => {
    const f = frames[id]
    const [left, top] = [ox + f[0], oy + f[1]]
    if (!(x >= left && x < left + f[2] && y >= top && y < top + f[3])) return null
    // Whole subtree off (`-nuc-hit` bit 2).
    if ((hitBits(id) & 2) !== 0) return null
    const children = [...(kids.get(id) ?? [])]
    if (children.every((c) => rank(c) !== undefined)) children.sort((a, b) => rank(a)! - rank(b)!)
    for (const c of children.reverse()) {
      const hit = test(c, left, top, x, y)
      if (hit !== null) return hit
    }
    return (hitBits(id) & 1) !== 0 ? null : id
  }
  const root = nodes[0].id
  return points.map(([x, y]) => {
    // The root's own position is where the solve put it: (0, 0).
    const f = frames[root]
    return test(root, -f[0], -f[1], x, y)
  })
}
