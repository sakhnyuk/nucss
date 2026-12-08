import {
  processColor,
  viewPropsSetters,
  type BoxShadow,
  type LinearGradientBackground,
  type SharedStyleProps,
  type SharedViewProps,
  type StyleProps,
} from 'nitro-ui-renderer'
import type { CssBoxShadow, CssView } from './CssView.nitro'
import { warnOnce } from './dev'
import { engine } from './engine'
import { applyInlineVars, isCustomProp, type CSSVars } from './inlineVars'
import { paintMask } from './paintMask'

/**
 * The `style` prop of nucss's `View`: NitroUI's `View` style (`StyleProps`), its linear gradient background
 * and box shadows included. Our view class draws all of its box.
 *
 * NitroUI's own setters do every property but the two its container view alone has; those two are NitroUI's logic
 * repeated (`containerStylePropSetters` in `nitro-ui-renderer/src/StylePropSetters.ts`, not exported): a gradient
 * equal to the last one is not sent again, nor a shadow list with the same values.
 */
export function viewStyle(
  view: CssView,
  next: (StyleProps & CSSVars) | undefined,
  previous: (StyleProps & CSSVars) | undefined,
): void {
  if (next === previous) return
  if (next?.androidBoxShadowRenderer !== undefined) {
    warnOnce(
      "nucss: style.androidBoxShadowRenderer does nothing on nucss's View, which draws its box shadows itself. " +
        "NitroUI's own View has it.",
    )
  }
  const gradient = isGradient(next?.background) ? next!.background : undefined
  const previousGradient = isGradient(previous?.background) ? previous!.background : undefined
  const nextShared = shared(next)
  const prevShared = shared(previous)
  if (nextShared !== prevShared) viewPropsSetters.style?.(view, nextShared, prevShared)
  applyInlineVars(view.layoutNodePtr, next, previous)
  if (gradient !== undefined) {
    if (previousGradient === undefined || !sameGradient(gradient, previousGradient)) {
      view.setBackgroundGradient({ ...gradient, colors: gradient.colors.map(processColor) })
    }
  } else if (previousGradient !== undefined && next?.background === undefined) {
    // The gradient went and no color took its place: NitroUI's setter of a removed background.
    view.setBackgroundColor(undefined)
  }
  const shadows = next?.boxShadow
  if (shadows !== previous?.boxShadow && !sameShadows(shadows, previous?.boxShadow)) {
    view.setBoxShadows(shadows?.map(boxShadow) ?? [])
  }
  setPaintMask(view, { style: paintMask(next) })
}

/**
 * The style without what NitroUI's shared setters can't take: a gradient background, box shadows,
 * and CSS custom properties (`--*`). Returns `undefined` with 0 allocations when nothing remains.
 */
function shared(style: (StyleProps & CSSVars) | undefined): SharedStyleProps | undefined {
  if (style === undefined) return undefined
  let out: Record<string, unknown> | undefined
  for (const key in style) {
    if (key === 'boxShadow' || key === 'androidBoxShadowRenderer' || isCustomProp(key)) continue
    const value = (style as Record<string, unknown>)[key]
    if (key === 'background' && isGradient(value as StyleProps['background'])) continue
    ;(out ??= {})[key] = value
  }
  return out as SharedStyleProps | undefined
}

function isGradient(value: StyleProps['background']): value is LinearGradientBackground {
  return typeof value === 'object' && value !== null
}

function sameGradient(a: LinearGradientBackground, b: LinearGradientBackground): boolean {
  return (
    a.start?.x === b.start?.x &&
    a.start?.y === b.start?.y &&
    a.end?.x === b.end?.x &&
    a.end?.y === b.end?.y &&
    sameArray(a.colors, b.colors) &&
    (a.locations === b.locations ||
      (a.locations !== undefined && b.locations !== undefined && sameArray(a.locations, b.locations)))
  )
}

function sameShadows(a: readonly BoxShadow[] | undefined, b: readonly BoxShadow[] | undefined): boolean {
  if (a === undefined || b === undefined || a.length !== b.length) return a === b
  return a.every((s, i) => {
    const t = b[i]!
    return (
      s === t ||
      (s.color === t.color &&
        s.offsetX === t.offsetX &&
        s.offsetY === t.offsetY &&
        s.blurRadius === t.blurRadius &&
        s.spreadDistance === t.spreadDistance &&
        s.inset === t.inset)
    )
  })
}

function sameArray(a: readonly unknown[], b: readonly unknown[]): boolean {
  return a === b || (a.length === b.length && a.every((v, i) => v === b[i]))
}

function boxShadow(s: BoxShadow): CssBoxShadow {
  return {
    offsetX: s.offsetX,
    offsetY: s.offsetY,
    blurRadius: s.blurRadius ?? 0,
    spreadDistance: s.spreadDistance ?? 0,
    color: processColor(s.color),
    inset: s.inset ?? false,
  }
}

/** The CSS properties a `layout` prop sets that are paint on our view: its border width and its overflow clip. */
export function layoutPaintMask(layout: SharedViewProps['layout']): string {
  const names: string[] = []
  if (layout?.borderWidth !== undefined) {
    names.push('border-top-width', 'border-right-width', 'border-bottom-width', 'border-left-width')
    names.push('border-top-color', 'border-right-color', 'border-bottom-color', 'border-left-color')
  }
  if (layout?.overflow !== undefined) names.push('overflow-x', 'overflow-y')
  return names.join(',')
}

const masks = new WeakMap<object, { style: string; layout: string }>()

/**
 * Tells the engine the paint a view's inline props set — its `style` prop's and, on our view, its `layout` prop's
 * border width and overflow — so it leaves those to the view.
 */
export function setPaintMask(view: { layoutNodePtr: number }, part: { style?: string; layout?: string }): void {
  const last = masks.get(view) ?? { style: '', layout: '' }
  const next = { ...last, ...part }
  if (next.style === last.style && next.layout === last.layout && masks.has(view)) return
  masks.set(view, next)
  engine.setInlinePaint(view.layoutNodePtr, [next.style, next.layout].filter(Boolean).join(','))
}
