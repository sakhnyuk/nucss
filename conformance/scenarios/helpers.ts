import type { LayoutStyleProps, SNode, TextSpec } from '../lib/types'

/** A node whose id is filled in later by `withIds`. */
export type Draft = Omit<SNode, 'id' | 'children'> & { id?: string; children?: Draft[] }

export const view = (layout: LayoutStyleProps | undefined, children: Draft[] = [], id?: string): Draft => ({
  id,
  layout,
  children,
})
export const text = (words: number, layout?: LayoutStyleProps, id?: string, extra?: Omit<TextSpec, 'words'>): Draft => ({
  id,
  layout,
  text: { words, ...extra },
})
export const box = (width: number, height: number, id?: string): Draft => ({ id, layout: { width, height } })

/** Gives every node without an explicit id a path id: r, r.0, r.0.1, … */
export function withIds(draft: Draft, path = 'r'): SNode {
  const id = draft.id ?? path
  return {
    id,
    layout: draft.layout,
    text: draft.text,
    children: draft.children?.map((child, i) => withIds(child, `${path}.${i}`)),
  }
}
