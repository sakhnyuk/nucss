// Scenario model of the CSS conformance check: one stylesheet and one element tree, laid out by Chrome and by
// nucss's engine.

/**
 * The `layout` prop of nucss's components (NitroUI's `layout` prop, and `display`): the engine applies it as
 * the app does (NitroUI's own `applyLayoutProps`, the package's field mask, `nuc_node_set_display`); Chrome gets the
 * same values as an inline `style=""` (`inlineStyle`).
 */
export interface LayoutProp {
  width?: number | string
  height?: number | string
  minWidth?: number | string
  maxWidth?: number | string
  minHeight?: number | string
  maxHeight?: number | string
  aspectRatio?: number
  flex?: number
  flexGrow?: number
  flexShrink?: number
  flexDirection?: 'row' | 'column' | 'row-reverse' | 'column-reverse'
  flexWrap?: 'nowrap' | 'wrap' | 'wrap-reverse'
  gap?: number
  rowGap?: number
  columnGap?: number
  justifyContent?: 'flex-start' | 'center' | 'flex-end' | 'space-between' | 'space-around' | 'space-evenly'
  alignItems?: 'flex-start' | 'flex-end' | 'center' | 'stretch' | 'baseline'
  alignSelf?: 'auto' | 'flex-start' | 'flex-end' | 'center' | 'stretch' | 'baseline'
  position?: 'static' | 'relative' | 'absolute'
  left?: number | string
  right?: number | string
  top?: number | string
  bottom?: number | string
  margin?: number | 'auto'
  marginHorizontal?: number | 'auto'
  marginVertical?: number | 'auto'
  marginLeft?: number | 'auto'
  marginRight?: number | 'auto'
  marginTop?: number | 'auto'
  marginBottom?: number | 'auto'
  padding?: number
  paddingHorizontal?: number
  paddingVertical?: number
  paddingLeft?: number
  paddingRight?: number
  paddingTop?: number
  paddingBottom?: number
  borderWidth?: number
  overflow?: 'visible' | 'hidden' | 'scroll'
  display?: 'block' | 'flex' | 'grid' | 'none'
}

/**
 * One element: a `<div class="…">` in Chrome, a node of one of nucss's components (element View) in the
 * engine, with or without a `className`: both are CSS boxes.
 */
export interface CNode {
  /** Class list, space separated; may be empty (a component without `className`). */
  cls: string
  /** The component's `layout` prop: an inline style. */
  layout?: LayoutProp
  /** Name used in reports. Defaults to `n<preorder index>`. */
  id?: string
  /**
   * A text leaf: `words` words of `wordWidth` x `lineHeight` points with no spaces, wrapping between words to the
   * available width. Chrome: inline-block `<i>` elements; the engine: a measure callback (see measure.ts).
   */
  words?: number
  /**
   * A scroll view: in the engine element ScrollView with its anonymous content node (NUCElementScrollContent)
   * holding the children, as the package's `ScrollView` builds it; in Chrome a `<div>` (its CSS declares the
   * `overflow` a ScrollView has by default). Children frames are compared relative to the scroll view.
   */
  scroll?: boolean
  /**
   * A text whose styles are read (the value checks, tailwind.ts): element Text in the engine, an element holding
   * text in Chrome. Its frame is the text's measured size, which is the platform's business: it is not compared.
   */
  styledText?: boolean
  /**
   * States of the element that only a pointer or the keyboard sets, forced for the check: in the engine its state
   * bits, in Chrome `CSS.forcePseudoState`.
   */
  states?: NodeState[]
  /**
   * `data-*` / `aria-*` attributes: in Chrome on the element, in the engine through `nuc_node_set_attribute`.
   * Not `data-id` / `data-scroll`: the Chrome page uses them.
   */
  attrs?: Record<string, string>
  /**
   * A form control: Chrome's `<button>` (a `View` given `disabled`) or `<input>` (a `TextInput`), with
   * `disabled`, `readOnly`, and `inert` on any element. Give a control its size in the CSS: their intrinsic
   * sizes differ.
   */
  tag?: 'button' | 'input'
  disabled?: boolean
  readOnly?: boolean
  inert?: boolean
  /** Its own frame is not compared: an element with no box in Chrome (`display: contents`) whose view spans its parent. */
  noFrame?: boolean
  children?: CNode[]
}

export type NodeState = 'hover' | 'active' | 'focus'

export interface CssScenario {
  /** `group/name`, unique. */
  name: string
  css: string
  /** The root element's size in both worlds, and the window (media queries, vw/vh). Default 500 x 300;
   *  headless Chrome's viewport is never narrower than 500. */
  viewport?: { width: number; height: number }
  root: CNode
  /**
   * The document root's classes and `data-*` / `aria-*` attributes: Chrome's `<html>`, the engine's document root
   * (`nuc_document_root`, nucss's `documentElement`).
   */
  document?: { cls?: string; attrs?: Record<string, string> }
  /** Text metrics of this scenario's text leaves. Default 30 x 20. */
  text?: { wordWidth?: number; lineHeight?: number }
  /**
   * Points where a press lands, in the root's coordinates: Chrome's `elementFromPoint`, against the engine's model
   * of the platforms' hit-testing (hits.ts). Compared as the id of the element hit (`null`: none).
   */
  hits?: Hit[]
  /**
   * Frames where nucss departs from Chrome on purpose, by node id (`<id>:scroll` for a scroll view's
   * scrollable area): the engine's frame must be the one given here, Chrome's is reported beside it, and the frame
   * doesn't make the scenario differ.
   */
  frameDepartures?: FrameDeparture[]
  notes?: string
}

export interface FrameDeparture {
  id: string
  /** The engine's frame, checked. */
  engine: Frame
  departs: string
}

export interface Hit {
  at: [number, number]
  /**
   * The point shows a place where nucss departs from CSS on purpose (docs/STACKING.md), named here: both
   * answers are reported, and the point doesn't make the scenario differ.
   */
  departs?: string
}

/** x, y relative to the parent's border box; width, height of the border box. */
export type Frame = [number, number, number, number]

export interface FlatNode {
  id: string
  cls: string
  layout?: LayoutProp
  words?: number
  scroll?: boolean
  styledText?: boolean
  states?: NodeState[]
  attrs?: Record<string, string>
  tag?: 'button' | 'input'
  disabled?: boolean
  readOnly?: boolean
  inert?: boolean
  noFrame?: boolean
  parent: string | null
}

export const DEFAULT_VIEWPORT = { width: 500, height: 300 }
export const DEFAULT_WORD_WIDTH = 30
export const DEFAULT_LINE_HEIGHT = 20

/** Assigns ids in preorder and returns the nodes in that order. */
export function flatten(root: CNode): FlatNode[] {
  const out: FlatNode[] = []
  const seen = new Set<string>()
  const walk = (n: CNode, parent: string | null) => {
    const id = n.id ?? `n${out.length}`
    if (seen.has(id)) throw new Error(`duplicate id ${id}`)
    seen.add(id)
    n.id = id
    if (n.tag === 'input' && (n.children?.length ?? 0) > 0) throw new Error('an input has no children')
    for (const a of Object.keys(n.attrs ?? {})) {
      if (!/^((data|aria)-|dir$|role$)/.test(a) || a === 'data-id' || a === 'data-scroll') throw new Error(`attribute ${a}: only data-* / aria-* / dir / role, not data-id / data-scroll`)
    }
    out.push({
      id,
      cls: n.cls,
      layout: n.layout,
      words: n.words,
      scroll: n.scroll,
      styledText: n.styledText,
      states: n.states,
      attrs: n.attrs,
      tag: n.tag,
      disabled: n.disabled,
      readOnly: n.readOnly,
      inert: n.inert,
      noFrame: n.noFrame,
      parent,
    })
    for (const c of n.children ?? []) walk(c, id)
  }
  walk(root, null)
  return out
}

// ---- Tree helpers for scenario files ----

/** An element: `el('a b', child, child)`. */
export function el(cls: string, ...children: CNode[]): CNode {
  return { cls, children }
}

/** A scroll view (see `CNode.scroll`). */
export function scroll(cls: string, ...children: CNode[]): CNode {
  return { cls, scroll: true, children }
}

/** A text leaf of `words` words. */
export function text(cls: string, words: number): CNode {
  return { cls, words }
}

/** `n` elements with the same class list. */
export function many(n: number, cls: string): CNode[] {
  return Array.from({ length: n }, () => el(cls))
}

const px = (v: number | string): string => (typeof v === 'number' ? `${v}px` : v)

/**
 * A `layout` prop as the inline CSS Chrome gets: each field as NitroUI's `applyLayoutProps` sets it
 * (`nitro-ui-renderer/src/LayoutPropSetters.ts`): `flex: n` is `flex-grow: max(0, n)`, `flex-shrink: max(0, -n)` and
 * `flex-basis: 0` for n > 0 (else `auto`); a side's margin or padding is its own, else its axis's, else the
 * shorthand's; a gap is its axis's, else `gap`; `borderWidth` is a border of that width on every side (the engine's
 * layout takes the width whatever the style, so Chrome's is `solid` and transparent).
 */
export function inlineStyle(l: LayoutProp): string {
  const out: string[] = []
  const put = (name: string, value: string | number | undefined) => {
    if (value !== undefined) out.push(`${name}:${value}`)
  }
  for (const [key, name] of [
    ['width', 'width'], ['height', 'height'], ['minWidth', 'min-width'], ['maxWidth', 'max-width'],
    ['minHeight', 'min-height'], ['maxHeight', 'max-height'], ['left', 'left'], ['right', 'right'], ['top', 'top'],
    ['bottom', 'bottom'],
  ] as const) {
    const v = l[key]
    if (v !== undefined) put(name, px(v))
  }
  put('aspect-ratio', l.aspectRatio)
  const flex = l.flex ?? 0
  if (l.flex !== undefined || l.flexGrow !== undefined) put('flex-grow', l.flexGrow ?? Math.max(0, flex))
  if (l.flex !== undefined || l.flexShrink !== undefined) put('flex-shrink', l.flexShrink ?? Math.max(0, -flex))
  if (l.flex !== undefined) put('flex-basis', flex > 0 ? '0px' : 'auto')
  put('flex-direction', l.flexDirection)
  put('flex-wrap', l.flexWrap)
  if (l.rowGap !== undefined || l.gap !== undefined) put('row-gap', px(l.rowGap ?? l.gap!))
  if (l.columnGap !== undefined || l.gap !== undefined) put('column-gap', px(l.columnGap ?? l.gap!))
  put('justify-content', l.justifyContent)
  put('align-items', l.alignItems)
  put('align-self', l.alignSelf)
  put('position', l.position)
  const sides = [
    ['left', 'Left', 'Horizontal'], ['right', 'Right', 'Horizontal'], ['top', 'Top', 'Vertical'], ['bottom', 'Bottom', 'Vertical'],
  ] as const
  for (const [side, Side, Axis] of sides) {
    const m = l[`margin${Side}`] ?? l[`margin${Axis}`] ?? l.margin
    if (m !== undefined) put(`margin-${side}`, m === 'auto' ? 'auto' : px(m))
    const p = l[`padding${Side}`] ?? l[`padding${Axis}`] ?? l.padding
    if (p !== undefined) put(`padding-${side}`, px(p))
  }
  if (l.borderWidth !== undefined) put('border', `${l.borderWidth}px solid transparent`)
  put('overflow', l.overflow)
  put('display', l.display)
  return out.join(';')
}
