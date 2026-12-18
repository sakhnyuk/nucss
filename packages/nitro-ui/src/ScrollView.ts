import { accessibility } from './accessibility'
import { withAttributes, type AttributeProps } from './attributes'
import { registerView, viewPropsSetters, type ScrollViewProps as NitroScrollViewProps, type SharedViewProps } from 'nitro-ui-renderer'
import { ScrollView as ScrollViewHybrid, ScrollViewContent as ScrollViewContentHybrid } from 'nitro-ui-renderer/hybrids'
import { createElement, type ReactNode } from 'react'
import { className, layout, style, type WithCssLayout } from './components'
import { Element, engine, followEnvironment } from './engine'
import type { CSSVars } from './inlineVars'

/**
 * A scroll view with a `className`; its children are what scrolls. The props of NitroUI's `ScrollView` are its own:
 * `onScroll`, the indicators, `contentInsetAdjustmentBehavior`, `isNestedScrollingEnabled`, and a `ref` to NitroUI's
 * native scroll view.
 */
export type ScrollViewProps = WithCssLayout<Omit<NitroScrollViewProps, 'style'>> & {
  style?: NonNullable<NitroScrollViewProps['style']> & CSSVars
  className?: string
  children?: ReactNode
} & AttributeProps

declare module 'nitro-ui-renderer' {
  interface ViewDefinitionMap {
    CssScrollView: { view: ViewDefinitionMap['ScrollView']['view']; props: ScrollViewProps }
    CssScrollViewContent: { view: ViewDefinitionMap['ScrollViewContent']['view']; props: SharedViewProps }
  }
}

/**
 * NitroUI's scroll view, its own props repeated here because NitroUI does not export their setters (copied from
 * NitroUI, Copyright (c) 2026 Margelo, MIT: the licence is in this package's THIRD-PARTY-NOTICES.md).
 */
const CssScrollView = registerView(
  'CssScrollView',
  () => {
    followEnvironment()
    const view = new ScrollViewHybrid()
    engine.setElement(view.layoutNodePtr, Element.ScrollView)
    return view
  },
  withAttributes({
    ...viewPropsSetters,
    layout,
    style,
    className,
    showsVerticalScrollIndicator(view, value) {
      view.showsVerticalScrollIndicator = value ?? true
    },
    showsHorizontalScrollIndicator(view, value) {
      view.showsHorizontalScrollIndicator = value ?? true
    },
    contentInsetAdjustmentBehavior(view, value) {
      view.contentInsetAdjustmentBehavior = value ?? 'automatic'
    },
    isNestedScrollingEnabled(view, value) {
      view.isNestedScrollingEnabled = value
    },
    // NitroUI's component hands the handler to its view from a layout effect; a setter does the same in the commit.
    onScroll(view, handler) {
      view.setOnScroll(handler)
    },
  }, engine, accessibility),
)

/** The scroll view's content view: CSS has no such box, the engine hides it (`NUCElementScrollContent`). */
const CssScrollViewContent = registerView(
  'CssScrollViewContent',
  () => {
    const view = new ScrollViewContentHybrid()
    engine.setElement(view.layoutNodePtr, Element.ScrollContent)
    return view
  },
  viewPropsSetters,
)

/**
 * A scroll view, a CSS scroll container with a `className` or without (`overflow: scroll`, the element's own
 * default; NitroUI's own `ScrollView` grows to fill instead): it sizes as its CSS and `layout` say (give it a
 * height or `flex: 1`, as on the web), and lays out its children with its own `display`, `padding` and `gap`. The
 * children are wrapped in NitroUI's `ScrollViewContent` here; write them directly.
 */
export function ScrollView({ children, ...props }: ScrollViewProps) {
  return createElement(CssScrollView, props, createElement(CssScrollViewContent, null, children))
}
