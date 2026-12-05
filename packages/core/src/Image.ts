import { withAttributes, type AttributeProps } from './attributes'
import { NitroModules } from 'nitro-core'
import { processColor, registerView, viewPropsSetters, type ImageProps as NitroImageProps, type ViewDefinitionMap } from 'nitro-ui-renderer'
import { createElement } from 'react'
import { className, layout, type WithCssLayout } from './components'
import { Element, engine, followEnvironment } from './engine'
import { paintMask } from './paintMask'

/** An image with a `className`. */
export type ImageProps = WithCssLayout<NitroImageProps> & { className?: string } & AttributeProps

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
 * NitroUI's native image view. NitroUI's package exports its `Image` component but not the view's
 * class, so it is taken by its registered name, as NitroUI's own generated code does.
 */
function createImageView(): ImageView {
  const ImageViewClass = NitroModules.getHybridClass('renderer.ImageView') as new () => ImageView
  return new ImageViewClass()
}

/**
 * The image's `style` prop: NitroUI's shared view styles, its `tintColor` and its `filter`
 * (drop shadows), as NitroUI's `Image` applies them (its setters are not exported: copied from NitroUI,
 * Copyright (c) 2026 Margelo, MIT: the licence is in this package's THIRD-PARTY-NOTICES.md).
 */
function imageStyle(view: ImageView, next: ImageStyle | undefined, previous: ImageStyle | undefined): void {
  viewPropsSetters.style?.(view, next, previous)
  if (next?.tintColor !== previous?.tintColor) {
    view.setTintColor(next?.tintColor === undefined ? undefined : processColor(next.tintColor))
  }
  if (next?.filter !== previous?.filter) {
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

const CssImage = registerView(
  'CssImage',
  () => {
    followEnvironment()
    const view = createImageView()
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
    image(view, value) {
      view.image = value
    },
    recyclingKey(view, value) {
      view.recyclingKey = value
    },
    decodeSize(view, value) {
      view.decodeSize = value
    },
    resizeMode(view, value) {
      view.resizeMode = value
    },
  }, engine),
)

/**
 * NitroUI's `Image` with a `className`. CSS sizes it (`width`, `height`, `aspect-ratio`) and
 * `object-fit` sets how the picture fills it; a `resizeMode` prop beats `object-fit`, as an
 * inline style. SHORTCUT: no intrinsic size yet: an image CSS doesn't size is 0 × 0, as
 * NitroUI's own `Image` (its loader decodes the picture to the view's size, so the view can't
 * learn the picture's natural size from it).
 */
export function Image(props: ImageProps) {
  const inline = new Set(paintMask(props.style).split(',').filter(Boolean))
  if (props.resizeMode !== undefined) inline.add('object-fit')
  if (props.style?.filter !== undefined) inline.add('filter')
  return createElement(CssImage, { ...props, inlinePaint: [...inline].join(',') })
}
