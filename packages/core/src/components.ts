import {
  processColor,
  registerView,
  viewPropsSetters,
  type SharedViewProps,
  type StyleProps,
  type TextProps as NitroTextProps,
} from 'nitro-ui-renderer'
import { Label, type View as NativeView } from 'nitro-ui-renderer/hybrids'
import { CssView } from './CssView.nitro'
import { createElement, useContext, type ReactNode, type RefAttributes } from 'react'
import { warnOnce } from './dev'
import { Element, engine, followEnvironment } from './engine'
import { applyInlineVars, stripVars, type CSSVars } from './inlineVars'
import { layoutMask } from './layoutMask'
import { motionEventSetters, type MotionEventProps } from './motionEvents'
import { paintMask } from './paintMask'
import { accessibility, hasLive, notifyLiveTextChanged } from './accessibility'
import { controlSetters, Flag, setViewFlags, withAttributes, type AttributeProps, type DisabledProps } from './attributes'
import { firstStrongRtl, textDirAutoRtl } from './dir'
import { tracker } from './tracker'
import { layoutPaintMask, setPaintMask, viewStyle } from './viewStyle'
import type { CssRichText } from './CssRichText.nitro'
import {
  hasElement,
  joined,
  newRichText,
  onPress,
  richTextSetters,
  runInline,
  split,
  TextRunHost,
  TextSlot,
} from './textRuns'

/**
 * The `layout` prop of nucss's components: NitroUI's, and `display` (NitroUI's has none). Every component of
 * ours is a CSS box, `display: block` unless CSS or this says otherwise; the prop is its inline style.
 */
export type CssLayoutProps = NonNullable<SharedViewProps['layout']> & { display?: 'block' | 'flex' | 'grid' | 'none' }

/** A component's props with nucss's {@link CssLayoutProps}. */
export type WithCssLayout<P> = Omit<P, 'layout'> & { layout?: CssLayoutProps }

/**
 * The `style` prop of nucss's `View`: NitroUI's, without `androidBoxShadowRenderer`. That one picks between the two
 * shadow renderers of NitroUI's own container view; this view draws its shadows itself, one way.
 */
export type ViewStyleProps = Omit<StyleProps, 'androidBoxShadowRenderer'> & CSSVars

/**
 * A view, a CSS box (`display: block` unless its CSS or `layout` say otherwise), its classes matched by the app's
 * stylesheet. Its `layout` and `style` props are its inline style: they beat CSS for what they set.
 */
export type ViewProps = WithCssLayout<Omit<SharedViewProps, 'style'>> & { style?: ViewStyleProps } & { className?: string } &
  MotionEventProps &
  AttributeProps &
  DisabledProps

/**
 * A text with a `className`. Its children are text (strings and numbers) and nested texts: a `Text` inside a `Text`,
 * written directly or rendered by any component, is a run of the same paragraph, styled by CSS as an inline element.
 *
 * NitroUI's `iosRenderer` is not among its props: the Core Text renderer draws one line from the label's own props,
 * so no CSS text style reaches it. NitroUI's own `Text` has it.
 *
 * Its `ref` is a native view: NitroUI's label, or nucss's own label when the text has nested texts, or a run when it
 * is nested itself. What all three share is typed; a label's own members (`lineCount`, …) need a cast.
 */
export type TextProps = Omit<WithCssLayout<NitroTextProps>, 'children' | 'iosRenderer' | 'numberOfLines' | 'style'> & {
  style?: NonNullable<NitroTextProps['style']> & CSSVars
  className?: string
  children?: ReactNode
  /** Maximum number of lines; zero allows any number. It overrides CSS's `line-clamp`. */
  numberOfLines?: number
  /**
   * Called when the text is pressed: a nested text's characters, or for a text that is not nested its whole box
   * but its nested texts that have a handler of their own.
   */
  onPress?: () => void
} & MotionEventProps &
  AttributeProps &
  RefAttributes<NativeView>

/** A text host's props: the text's, without what React keeps for itself. */
type TextHostProps = Omit<TextProps, 'children' | 'ref' | 'key'>

/** The host props of {@link Text}: the inline paint it computes from its props, and its text. */
type CssTextProps = TextHostProps & { inlinePaint?: string; text?: string; autoDirRtl?: boolean }

/** The host props of a text with nested texts: its strings as `content`, its nested texts as children. */
type CssRichTextProps = Omit<TextHostProps, 'text'> & {
  inlinePaint?: string
  content?: string[]
  autoDirRtl?: boolean
  children?: ReactNode
}

/** The native view of {@link View}: our own class (src/CssView.nitro.ts). */
type ContainerView = CssView

declare module 'nitro-ui-renderer' {
  interface ViewDefinitionMap {
    CssView: { view: ContainerView; props: ViewProps }
    CssText: { view: Label; props: CssTextProps }
    CssRichText: { view: CssRichText; props: CssRichTextProps }
  }
}

/**
 * The `layout` prop: NitroUI's setter, then the fields the object has, so that on a view CSS
 * reaches the prop beats CSS on exactly those fields.
 */
export const layout = (
  view: Parameters<NonNullable<typeof viewPropsSetters.layout>>[0],
  next: CssLayoutProps | undefined,
  previous?: CssLayoutProps,
): void => {
  // NitroUI's setter takes no `display` (it skips a field it doesn't know).
  viewPropsSetters.layout?.(view, next, previous)
  engine.setInlineMask(view.layoutNodePtr, layoutMask(next))
  if (next?.display !== previous?.display) engine.setDisplay(view.layoutNodePtr, DISPLAY[next?.display ?? 'unset'])
}

const DISPLAY = { unset: 0, block: 1, flex: 2, grid: 3, none: 4 } as const

const PRESSED = 1
const HOVER = 16
let windowObserved = 0

/**
 * `:active` and `:hover` observers for a view, once a rule can read them on it (`states`: what
 * the engine says rules read on the node with its element and classes now, `.btn:active` on a
 * `.btn`, `.group:hover .x` on a `.group`). The tracker adds them once per view.
 */
function trackStates(view: { layoutNodePtr: number }, states: number): void {
  if ((states & (PRESSED | HOVER)) !== 0) tracker.track(view as ContainerView)
}

/**
 * Native observers for a new view: its states (see {@link trackStates}); the window (size, safe
 * area, text size) from the first views on (each window is observed once natively; a few early
 * calls cover a view created before it is in a window).
 */
function observe(view: ContainerView, states: number): void {
  trackStates(view, states)
  if (windowObserved < 8) {
    windowObserved++
    tracker.observeWindow(view)
  }
}

/** The `style` prop: NitroUI's setter (with `--*` filtered out), inline custom properties, then paint mask. */
export const style = (
  view: Parameters<NonNullable<typeof viewPropsSetters.style>>[0],
  next: (Parameters<NonNullable<typeof viewPropsSetters.style>>[1] & CSSVars) | undefined,
  previous?: (Parameters<NonNullable<typeof viewPropsSetters.style>>[1] & CSSVars) | undefined,
): void => {
  if (next === previous) return
  const nextClean = stripVars(next)
  const prevClean = stripVars(previous)
  if (nextClean !== prevClean) {
    viewPropsSetters.style?.(view, nextClean, prevClean)
    engine.setInlinePaint(view.layoutNodePtr, paintMask(nextClean))
  }
  if (nextClean !== next || prevClean !== previous) {
    applyInlineVars(view.layoutNodePtr, next, previous)
  }
}

/** The `style` prop for `Text`: `inlinePaint` is computed by {@link Text}, so only NitroUI style and `--*` run here. */
const textStyle = (
  view: Parameters<NonNullable<typeof viewPropsSetters.style>>[0],
  next: (Parameters<NonNullable<typeof viewPropsSetters.style>>[1] & CSSVars) | undefined,
  previous?: (Parameters<NonNullable<typeof viewPropsSetters.style>>[1] & CSSVars) | undefined,
): void => {
  if (next === previous) return
  const nextClean = stripVars(next)
  const prevClean = stripVars(previous)
  if (nextClean !== prevClean) viewPropsSetters.style?.(view, nextClean, prevClean)
  if (nextClean !== next || prevClean !== previous) {
    applyInlineVars(view.layoutNodePtr, next, previous)
  }
}

/** Hands a view's `className` to the engine. */
export function className(view: { layoutNodePtr: number }, value: string | undefined): void {
  engine.setClassName(view.layoutNodePtr, value ?? '')
}

/** {@link className} for a `View`: its state observers follow its classes. */
function viewClassName(view: { layoutNodePtr: number }, value: string | undefined): void {
  trackStates(view, engine.setClassName(view.layoutNodePtr, value ?? ''))
}

/**
 * The setters of {@link View}: NitroUI's, its `className` and inline styles, attributes, and `disabled` (see
 * {@link controlSetters}).
 */
const viewSetters = withAttributes(
  {
    ...viewPropsSetters,
    layout: (view: ContainerView, next: CssLayoutProps | undefined, previous?: CssLayoutProps) => {
      layout(view, next, previous)
      setPaintMask(view, { layout: layoutPaintMask(next) })
    },
    style: viewStyle,
    className: viewClassName,
    ...motionEventSetters,
    ...controlSetters(
      engine,
      (view: ContainerView, recognizers: GestureRecognizers) => viewPropsSetters.gestureRecognizers?.(view, recognizers),
      accessibility,
    ),
  },
  engine,
  accessibility,
)

type GestureRecognizers = Parameters<NonNullable<typeof viewPropsSetters.gestureRecognizers>>[1]

/** A view with a `className`, on a native view class of our own (src/CssView.nitro.ts). */
export const View = registerView(
  'CssView',
  () => {
    followEnvironment()
    const view = new CssView()
    observe(view, engine.setElement(view.layoutNodePtr, Element.View))
    return view
  },
  viewSetters,
)

/**
 * The host component behind {@link Text}. Its text props are NitroUI's own (`Text.tsx`), repeated
 * here because NitroUI does not export its setters (copied from NitroUI, Copyright (c) 2026 Margelo, MIT: the
 * licence is in this package's THIRD-PARTY-NOTICES.md).
 */
const CssText = registerView(
  'CssText',
  () => {
    followEnvironment()
    const label = new Label()
    engine.setElement(label.layoutNodePtr, Element.Text)
    // Its min-content width (its widest word), which CSS keeps it from shrinking below.
    tracker.trackMinContent(label)
    return label
  },
  withAttributes({
    ...viewPropsSetters,
    layout,
    style: textStyle,
    className,
    ...motionEventSetters,
    // The text's inline paint: its `style` prop and its own text props (computed by `Text`).
    inlinePaint: (view, names) => {
      engine.setInlinePaint(view.layoutNodePtr, names ?? '')
    },
    autoDirRtl: (view, value) => {
      setViewFlags(engine, view, Flag.AutoDirRtl, value === true)
    },
    text: (view, newText) => {
      view.text = newText
      if (hasLive) notifyLiveTextChanged(view)
    },
    color(view, value) {
      view.color = value === undefined ? 0x000000ff : processColor(value)
    },
    fontSize(view, value) {
      view.fontSize = value ?? 17
    },
    fontWeight(view, value) {
      view.fontWeight = value ?? 'regular'
    },
    font(view, value) {
      view.font = value
    },
    textAlign(view, value) {
      view.textAlign = value
    },
    lineHeight(view, value) {
      view.lineHeight = value
    },
    numberOfLines(view, value) {
      view.numberOfLines = value ?? 0
    },
    ellipsizeMode(view, value) {
      view.ellipsizeMode = value ?? 'tail'
    },
    gestureRecognizers(view, propValue) {
      const enableInteractions = propValue !== undefined && propValue != null
      // UILabel has gesture recognizers but its user interaction must be enabled explicitly.
      view.isUserInteractionEnabled = enableInteractions
      viewPropsSetters.gestureRecognizers?.(view, propValue)
    },
    onPress,
  }, engine, accessibility),
)

/** The host behind a {@link Text} that has nested texts: a label of our own that takes them (src/textRuns.ts). */
const CssRichTextHost = registerView(
  'CssRichText',
  newRichText,
  withAttributes({
    ...viewPropsSetters,
    layout,
    style: textStyle,
    className,
    ...motionEventSetters,
    inlinePaint: (view: CssRichText, names: string | undefined) => {
      engine.setInlinePaint(view.layoutNodePtr, names ?? '')
    },
    autoDirRtl: (view: CssRichText, value: boolean | undefined) => {
      setViewFlags(engine, view, Flag.AutoDirRtl, value === true)
    },
    ...richTextSetters,
  }, engine, accessibility),
)


/**
 * NitroUI's `Text` with a `className`, and with nested texts.
 *
 * NitroUI's renderer takes string children as text only for its own `Text` type (`shouldSetTextContent`), so this
 * component hands a text's strings to its native label as a prop. Three cases:
 *
 * - only strings and numbers, not inside another text: NitroUI's label, with the strings joined as its `text`;
 * - element children (nested texts, written directly or through any component): a label of our own that takes run
 *   children, with the strings around them as its `content`;
 * - inside another text: a run of that text's paragraph. It takes `className`, attributes, `onPress`, and `color`,
 *   `fontSize` and `fontWeight` as its inline style; a paragraph's or a view's props (`layout`, `style`,
 *   `textAlign`, `lineHeight`, `numberOfLines`, …) are the outer text's and do nothing on it.
 */
export function Text({ children, ...given }: TextProps) {
  const slot = useContext(TextSlot)
  if ('iosRenderer' in given) {
    // A prop of NitroUI's `Text` that a JavaScript caller, or a cast, can still pass.
    delete (given as { iosRenderer?: unknown }).iosRenderer
    warnOnce(
      "nucss: <Text iosRenderer> does nothing. CSS text styles are drawn by NitroUI's label renderer; its Core Text " +
        "renderer takes none of them. For a one-line label drawn by Core Text, use NitroUI's own Text and its props.",
    )
  }
  // The `ref` goes on to whichever host this text is: each has a native class of its own.
  const props = given as TextHostProps
  const isAutoDir = typeof props.dir === 'string' && props.dir.toLowerCase() === 'auto'
  if (slot !== undefined) {
    const { color, fontSize, fontWeight, text, ...run } = props
    const { content, elements } = split(children ?? text)
    const autoDirRtl = isAutoDir && textDirAutoRtl(children, text)
    return createElement(
      TextRunHost,
      { ...run, content, slot, inline: runInline(color, fontSize, fontWeight), ...(autoDirRtl ? { autoDirRtl: true } : null) },
      ...elements,
    )
  }
  const { color, fontSize, fontWeight, font, textAlign, lineHeight, numberOfLines, ellipsizeMode } = props
  const own = { color, fontSize, fontWeight, font, textAlign, lineHeight, numberOfLines, ellipsizeMode }
  const inlinePaint = paintMask(props.style, own)
  if (!hasElement(children)) {
    const plain = joined(children) ?? props.text
    const autoDirRtl = isAutoDir && firstStrongRtl(plain ?? '')
    return createElement(CssText, { ...props, text: plain, inlinePaint, ...(autoDirRtl ? { autoDirRtl: true } : null) })
  }
  const { content, elements } = split(children)
  const autoDirRtl = isAutoDir && textDirAutoRtl(children, props.text)
  return createElement(CssRichTextHost, { ...props, content, inlinePaint, ...(autoDirRtl ? { autoDirRtl: true } : null) }, ...elements)
}
