import { accessibility } from './accessibility'
import { withAttributes, type AttributeProps } from './attributes'
import { processColor, registerView, viewPropsSetters, type ImageProps as NitroImageProps, type ViewDefinitionMap } from 'nitro-ui-renderer'
import { isSameSymbol, loadSymbolImage, throwUnbundledMaterialSymbol } from 'nitro-ui-renderer/symbols'
import { ImageView as ImageViewHybrid } from 'nitro-ui-renderer/hybrids'
import { createElement, type RefAttributes } from 'react'
import { className, layout, type WithCssLayout } from './components'
import { Element, engine, followEnvironment } from './engine'
import { applyInlineVars, stripVars, type CSSVars } from './inlineVars'
import { imagePaintMask } from './paintMask'

/** An image with a `className`. Its `ref` is NitroUI's native image view. */
export type ImageProps = WithCssLayout<Omit<NitroImageProps, 'style'>> & {
  style?: NonNullable<NitroImageProps['style']> & CSSVars
  className?: string
} & AttributeProps &
  RefAttributes<ImageView>

/** The host props of {@link Image}: the inline paint it computes from its props. */
type CssImageProps = ImageProps & { inlinePaint?: string }

type ImageView = ViewDefinitionMap['Image']['view']
type ImageStyle = NonNullable<ImageProps['style']>

declare module 'nitro-ui-renderer' {
  interface ViewDefinitionMap {
    CssImage: { view: ViewDefinitionMap['Image']['view']; props: CssImageProps }
  }
}

/**
 * The image's `style` prop: NitroUI's shared view styles, its `tintColor` and its `filter`
 * (drop shadows), as NitroUI's `Image` applies them (its setters are not exported: copied from NitroUI,
 * Copyright (c) 2026 Margelo, MIT: the licence is in this package's THIRD-PARTY-NOTICES.md).
 */
function imageStyle(view: ImageView, next: ImageStyle | undefined, previous: ImageStyle | undefined): void {
  if (next === previous) return
  const nextClean = stripVars(next)
  const prevClean = stripVars(previous)
  if (nextClean !== prevClean) viewPropsSetters.style?.(view, nextClean, prevClean)
  if (nextClean !== next || prevClean !== previous) {
    applyInlineVars(view.layoutNodePtr, next, previous)
  }
  if (next?.tintColor !== previous?.tintColor) {
    view.setTintColor(next?.tintColor === undefined ? undefined : processColor(next.tintColor))
  }
  if (!sameFilter(next?.filter, previous?.filter)) {
    view.setDropShadows(
      (next?.filter ?? []).map(({ dropShadow }) => ({
        offsetX: dropShadow.offsetX,
        offsetY: dropShadow.offsetY,
        standardDeviation: dropShadow.standardDeviation ?? 0,
        color: processColor(dropShadow.color),
      })),
    )
  }
}

/** Whether two `filter` lists hold the same shadows: a list written inline is a new array at every render. */
function sameFilter(a: ImageStyle['filter'], b: ImageStyle['filter']): boolean {
  if (a === b) return true
  if (a === undefined || b === undefined || a.length !== b.length) return false
  for (let i = 0; i < a.length; i++) {
    const s = a[i]!.dropShadow
    const t = b[i]!.dropShadow
    if (s === t) continue
    if (s.color !== t.color || s.offsetX !== t.offsetX || s.offsetY !== t.offsetY || s.standardDeviation !== t.standardDeviation) return false
  }
  return true
}

const CssImage = registerView(
  'CssImage',
  () => {
    followEnvironment()
    const view = new ImageViewHybrid()
    engine.setElement(view.layoutNodePtr, Element.Image)
    return view
  },
  withAttributes({
    ...viewPropsSetters,
    layout,
    className,
    style: imageStyle,
    inlinePaint(view, names) {
      engine.setInlinePaint(view.layoutNodePtr, names ?? '')
    },
    image(view, value, previous) {
      if (value && 'sfSymbol' in value) {
        if (previous && 'sfSymbol' in previous && isSameSymbol(value, previous)) return
        view.image = loadSymbolImage(value)
        return
      }
      if (value && 'materialSymbol' in value) throwUnbundledMaterialSymbol(value)
      view.image = value
    },
    recyclingKey(view, value) {
      view.recyclingKey = value
    },
    decodeSize(view, value) {
      view.decodeSize = value
    },
    androidEnableHardwareBitmap(view, value) {
      view.androidEnableHardwareBitmap = value
    },
    resizeMode(view, value) {
      view.resizeMode = value
    },
  }, engine, accessibility),
)

/**
 * NitroUI's `Image` with a `className`. CSS sizes it (`width`, `height`, `aspect-ratio`) and
 * `object-fit` sets how the picture fills it; a `resizeMode` prop beats `object-fit`, as an
 * inline style. SHORTCUT: no intrinsic size yet: an image CSS doesn't size is 0 × 0, as
 * NitroUI's own `Image` (its loader decodes the picture to the view's size, so the view can't
 * learn the picture's natural size from it).
 */
export function Image(props: ImageProps) {
  const inlinePaint = imagePaintMask(props.style, props.resizeMode)
  return createElement(CssImage, inlinePaint === '' ? props : { ...props, inlinePaint })
}
