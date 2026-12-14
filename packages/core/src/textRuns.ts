import { Component, createContext, createElement, Fragment, isValidElement, type ReactNode } from 'react'
import { processColor, registerView, viewPropsSetters, type ColorValue } from 'nitro-ui-renderer'
import { hasLive, notifyLiveTextChanged } from './accessibility'
import { Flag, setViewFlags, withAttributes } from './attributes'
import { CssRichText } from './CssRichText.nitro'
import { CssTextRun } from './CssTextRun.nitro'
import { engine, followEnvironment } from './engine'
import { applyInlineVars, type CSSVars } from './inlineVars'

/**
 * Nested texts. A `Text` inside a `Text` is a run of the outer text's paragraph: one label, one measurement, native
 * line breaking, the run styled by CSS as an inline element is on the web.
 *
 * As in React Native, a nested text is a host instance of its own, so texts nest through any component
 * (`<Text>a <Bold>b</Bold></Text>`). Two host types of this package carry it: `CssRichText`, a label that takes run
 * children, for a text that has element children; `CssTextRun` for a text inside another. A text whose children
 * are only strings stays on NitroUI's `Label`, as before (`components.ts`).
 *
 * NitroUI's renderer makes no host instance for a string outside its own `Text`, so strings never reach React as
 * children here: a text joins the strings between its element children into its host's `content` prop (`n + 1`
 * strings around `n` element positions), and tells each element child its position through a context; a nested
 * text passes it on to its host as `slot`.
 */

/** Inside a text: the position among its parent text's element children that this subtree fills. */
export const TextSlot = createContext<number | undefined>(undefined)

/** Whether a text's children hold anything but strings and numbers (and what React renders as nothing). */
export function hasElement(children: ReactNode): boolean {
  if (children == null || typeof children === 'string' || typeof children === 'number' || typeof children === 'boolean') {
    return false
  }
  if (Array.isArray(children)) {
    for (const child of children) if (hasElement(child)) return true
    return false
  }
  return true
}

/** A text's plain children as one string: strings and numbers joined, the rest skipped. */
export function joined(children: ReactNode): string | undefined {
  if (typeof children === 'string') return children
  if (typeof children === 'number') return String(children)
  if (Array.isArray(children)) {
    let out = ''
    for (const child of children) out += joined(child) ?? ''
    return out
  }
  return undefined
}

/**
 * A text's children as its host's `content` (the strings around the element children) and the element children,
 * each inside the provider of its position. Arrays and fragments are flattened: their strings are this text's.
 */
export function split(children: ReactNode): { content: string[]; elements: ReactNode[] } {
  const content: string[] = ['']
  const elements: ReactNode[] = []
  const visit = (child: ReactNode): void => {
    if (child == null || typeof child === 'boolean') return
    if (typeof child === 'string' || typeof child === 'number') {
      content[content.length - 1] += String(child)
      return
    }
    if (Array.isArray(child)) {
      for (const each of child) visit(each)
      return
    }
    if (isValidElement(child) && child.type === Fragment) {
      visit((child.props as { children?: ReactNode }).children)
      return
    }
    const position = content.length - 1
    const key = isValidElement(child) && child.key != null ? child.key : `.${position}`
    const guarded = DEV && isValidElement(child) ? createElement(StringGuard, { name: nameOf(child.type) }, child) : child
    elements.push(createElement(TextSlot.Provider, { value: position, key }, guarded))
    content.push('')
  }
  visit(children)
  return { content, elements }
}

// ---------------------------------------------------------------------------------------------
// A string rendered inside a text by a component (development builds).

/**
 * What NitroUI's renderer throws when React hands it a string outside a text component (its host config's
 * `createTextInstance`, at NitroUI `2d2f0b0d660b`). Inside a `Text` that is a component that returned a string, or
 * a fragment with one: `split` above joins only the strings written in the text itself.
 */
const NO_TEXT_NODES = 'This should never be reached as we use the performance optimized shouldSetTextContent'

/** Whether this is a development build (`__DEV__` is the bundler's; absent outside one, in a unit test). */
const DEV = typeof __DEV__ !== 'undefined' && __DEV__

/** The error a text reports for it. Outer guards pass it on as it is. */
class TextStringError extends Error {}

/** A component's name for a message, from an element's type. */
function nameOf(type: unknown): string {
  if (typeof type === 'string') return type
  if (typeof type === 'function') return (type as { displayName?: string }).displayName || type.name || 'A component'
  if (typeof type === 'object' && type !== null) {
    const wrapped = type as { displayName?: string; type?: unknown; render?: unknown }
    return wrapped.displayName || nameOf(wrapped.type ?? wrapped.render)
  }
  return 'A component'
}

/**
 * Around each element written inside a text, in development builds only: says which component rendered a string,
 * in place of the renderer's own error. It keeps nothing: every other error is thrown on as it came, to the app's
 * own error boundaries (React reports it once more as caught here).
 */
class StringGuard extends Component<{ name: string; children?: ReactNode }, { failed: boolean; error: unknown }> {
  override state = { failed: false, error: undefined as unknown }

  static getDerivedStateFromError(error: unknown) {
    return { failed: true, error }
  }

  override render(): ReactNode {
    if (!this.state.failed) return this.props.children
    const { error } = this.state
    if (error instanceof Error && !(error instanceof TextStringError) && error.message.startsWith(NO_TEXT_NODES)) {
      const { name } = this.props
      const who = name === 'A component' ? 'A component' : `<${name}>`
      throw new TextStringError(
        `${who} inside a <Text> rendered a string. Only a string written directly in a <Text> is its text: ` +
          `make the component render a <Text> around the string (a space between two texts too: <Text> </Text>), ` +
          `or call a function that returns the string, <Text>{label(id)}</Text>.`,
        { cause: error },
      )
    }
    throw error
  }
}

// ---------------------------------------------------------------------------------------------
// Presses.

/** The handler of each element that can be pressed, by the id the engine knows it by. */
const handlers = new Map<number, () => void>()
/** A host view's id. Weak: an id dies with its view, and the engine says so (`gone`). */
const ids = new WeakMap<object, number>()
let lastId = 0
let listening = false

/** The `onPress` setter of a text host: the handler stays in JS, the engine learns only that the element can be pressed. */
export function onPress(view: { layoutNodePtr: number }, handler: (() => void) | undefined): void {
  const id = ids.get(view)
  if (handler === undefined) {
    if (id !== undefined) {
      handlers.delete(id)
      ids.delete(view)
      engine.setPress(view.layoutNodePtr, 0)
    }
    return
  }
  if (id !== undefined) {
    handlers.set(id, handler)
    return
  }
  if (!listening) {
    listening = true
    engine.setPressListener((pressed, gone) => {
      if (gone) handlers.delete(pressed)
      else handlers.get(pressed)?.()
    })
  }
  lastId += 1
  ids.set(view, lastId)
  handlers.set(lastId, handler)
  engine.setPress(view.layoutNodePtr, lastId)
}

// ---------------------------------------------------------------------------------------------
// Hosts.

/** A nested text's own props that are its inline style: `[flags, color, fontSize, fontWeight]` for the engine. */
export type RunInline = [flags: number, color: number, fontSize: number, fontWeight: number]

const WEIGHTS = { regular: 400, medium: 500, semibold: 600, bold: 700 } as const

/** The inline style of a nested text from its `color`, `fontSize` and `fontWeight` props; `undefined` for none. */
export function runInline(
  color: ColorValue | undefined,
  fontSize: number | undefined,
  fontWeight: keyof typeof WEIGHTS | undefined,
): RunInline | undefined {
  let flags = 0
  if (color !== undefined) flags |= 2
  if (fontSize !== undefined) flags |= 4
  if (fontWeight !== undefined) flags |= 8
  if (flags === 0) return undefined
  return [flags, color === undefined ? 0 : processColor(color), fontSize ?? 0, fontWeight === undefined ? 0 : WEIGHTS[fontWeight]]
}

type RunHostProps = {
  className?: string
  style?: Record<string, unknown> & CSSVars
  content?: string[]
  slot?: number
  onPress?: () => void
  inline?: RunInline
  autoDirRtl?: boolean
  children?: ReactNode
}

declare module 'nitro-ui-renderer' {
  interface ViewDefinitionMap {
    CssTextRun: { view: CssTextRun; props: RunHostProps }
  }
}

/** The host of a text inside a text: a run. No view on screen; its text draws its characters. */
export const TextRunHost = registerView(
  'CssTextRun',
  () => new CssTextRun(),
  withAttributes(
    {
      className(view: CssTextRun, value: string | undefined) {
        engine.setClassName(view.layoutNodePtr, value ?? '')
      },
      style(view: CssTextRun, next: (Record<string, unknown> & CSSVars) | undefined, previous?: Record<string, unknown> & CSSVars) {
        applyInlineVars(view.layoutNodePtr, next, previous)
      },
      content(view: CssTextRun, value: string[] | undefined) {
        view.content = value ?? []
      },
      slot(view: CssTextRun, value: number | undefined) {
        view.slot = value ?? 0
      },
      onPress,
      inline(view: CssTextRun, value: RunInline | undefined) {
        const [flags, color, fontSize, fontWeight] = value ?? [0, 0, 0, 0]
        engine.setRunInline(view.layoutNodePtr, flags, color, fontSize, fontWeight)
      },
      autoDirRtl(view: CssTextRun, value: boolean | undefined) {
        setViewFlags(engine, view, Flag.AutoDirRtl, value === true)
      },
    },
    engine,
  ),
)

type TextView = Parameters<NonNullable<typeof viewPropsSetters.gestureRecognizers>>[0]
const interactions = new WeakMap<TextView, { explicit?: boolean; hasGestures: boolean }>()

// Both label hosts default to taking touches only while they have gestures.
// Keep the explicit override across updates, regardless of setter order.
export const textInteractionSetters = {
  isUserInteractionEnabled(view: TextView, value: boolean | undefined) {
    const hasGestures = interactions.get(view)?.hasGestures ?? false
    interactions.set(view, { explicit: value, hasGestures })
    view.isUserInteractionEnabled = value ?? hasGestures
  },
  gestureRecognizers(view: TextView, value: Parameters<NonNullable<typeof viewPropsSetters.gestureRecognizers>>[1]) {
    const explicit = interactions.get(view)?.explicit
    const hasGestures = (value?.length ?? 0) > 0
    interactions.set(view, { explicit, hasGestures })
    view.isUserInteractionEnabled = explicit ?? hasGestures
    viewPropsSetters.gestureRecognizers?.(view, value)
  },
}

/** The setters of the label that takes run children: NitroUI's label's, by the same names. */
export const richTextSetters = {
  content(view: CssRichText, value: string[] | undefined) {
    view.content = value ?? []
    if (hasLive) notifyLiveTextChanged(view)
  },
  color(view: CssRichText, value: ColorValue | undefined) {
    view.color = value === undefined ? 0x000000ff : processColor(value)
  },
  fontSize(view: CssRichText, value: number | undefined) {
    view.fontSize = value ?? 17
  },
  fontWeight(view: CssRichText, value: keyof typeof WEIGHTS | undefined) {
    view.fontWeight = value ?? 'regular'
  },
  font(view: CssRichText, value: string | undefined) {
    view.font = value
  },
  textAlign(view: CssRichText, value: CssRichText['textAlign']) {
    view.textAlign = value
  },
  lineHeight(view: CssRichText, value: number | undefined) {
    view.lineHeight = value
  },
  numberOfLines(view: CssRichText, value: number | undefined) {
    view.numberOfLines = value ?? 0
  },
  ellipsizeMode(view: CssRichText, value: CssRichText['ellipsizeMode'] | undefined) {
    view.ellipsizeMode = value ?? 'tail'
  },
  ...textInteractionSetters,
  onPress,
}

/** A new label that takes run children, known to the engine as a text. */
export function newRichText(): CssRichText {
  followEnvironment()
  return new CssRichText()
}
