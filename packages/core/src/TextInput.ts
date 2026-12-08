import { A11yKey, a11yKey, accessibility } from './accessibility'
import { Flag, attributeValue, isAttribute, type AttributeProps, type DisabledProps } from './attributes'
import { firstStrongRtl } from './dir'
import { createElement, useLayoutEffect, useRef } from 'react'
import { TextInput as NitroTextInput, type TextInputProps as NitroTextInputProps, type TextInputRef } from 'nitro-ui-renderer'
import { Element, engine } from './engine'
import { extractVars, setCustomProperty, stripVars, type CSSVars } from './inlineVars'
import { paintMask } from './paintMask'
import { tracker } from './tracker'

/** NitroUI's `TextInput` with a `className`; `:focus` follows its editing. */
export type TextInputProps = Omit<NitroTextInputProps, 'style'> & {
  style?: NonNullable<NitroTextInputProps['style']> & CSSVars
  className?: string
} & AttributeProps &
  DisabledProps & {
  /** Read-only, as the web's `readonly`: focus and selection stay, edits don't, no keyboard. `:read-only` matches. */
  readOnly?: boolean
  /** React Native's name for the opposite of {@link readOnly}: `editable={false}` is read-only. */
  editable?: boolean
}

/**
 * NitroUI's `TextInput` with a `className`. NitroUI's text input is a component whose host and setters are its own
 * (not exported), so the class, the attributes, the flags and what its `style` prop sets reach the engine from a
 * layout effect, after the commit's layout: the engine lays out again then, before the frame is drawn.
 *
 * A text field is a form control: `:enabled` / `:disabled`, `:read-write` / `:read-only` apply. `disabled` takes
 * its touches (no focus, no editing); `readOnly` (or `editable={false}`) rejects edits and keeps focus and
 * selection, as the web's `readonly`.
 */
export function TextInput({
  className,
  ref,
  disabled,
  readOnly,
  editable,
  inert,
  onBeforeTextChange,
  ...rest
}: TextInputProps) {
  const input = useRef<TextInputRef | null>(null)
  const props: Record<string, unknown> = {}
  const attributes: Record<string, string> = {}
  for (const key in rest) {
    const value = (rest as Record<string, unknown>)[key]
    if (!isAttribute(key)) props[key] = value
    else {
      const text = attributeValue(value)
      if (text !== undefined) attributes[key.toLowerCase()] = text
    }
  }
  const rawVars = extractVars(rest.style)
  if (rest.style !== undefined) {
    props.style = stripVars(rest.style)
  }
  const readOnlyNow = readOnly === true || editable === false
  const flags =
    Flag.Control | (disabled === true ? Flag.Disabled : 0) | (readOnlyNow ? Flag.ReadOnly : 0) | (inert === true ? Flag.Inert : 0)
  const isAutoDir = attributes.dir?.toLowerCase() === 'auto'
  const baseFlagsRef = useRef(flags)
  const autoDirRtlRef = useRef(false)
  const sent = useRef<Record<string, string>>({})
  const sentA11yFlags = useRef(0)
  const prevPlaceholder = useRef(rest.placeholder)
  useLayoutEffect(() => {
    const view = input.current
    if (view === null) return
    engine.setElement(view.layoutNodePtr, Element.TextInput)
    tracker.trackFocus(view)
  }, [])
  // The `style` prop is the field's inline style: the engine leaves what it sets to NitroUI, which has just applied
  // it. Before the class reaches the engine, so that no rule paints over the prop first.
  const inlinePaint = paintMask(rest.style)
  const sentPaint = useRef('')
  useLayoutEffect(() => {
    const view = input.current
    if (view === null || inlinePaint === sentPaint.current) return
    sentPaint.current = inlinePaint
    engine.setInlinePaint(view.layoutNodePtr, inlinePaint)
    engine.relayout()
  }, [inlinePaint])
  const sentVars = useRef<Record<string, unknown> | undefined>(undefined)
  useLayoutEffect(() => {
    const view = input.current
    if (view === null) return
    const before = sentVars.current
    if (before === undefined && rawVars === undefined) return
    let changed = false
    if (before !== undefined) {
      for (const name in before) {
        if (rawVars === undefined || !(name in rawVars)) {
          const old = before[name]
          if (old !== undefined && old !== null && old !== '') {
            engine.setCustomProperty(view.layoutNodePtr, name, undefined)
            changed = true
          }
        }
      }
    }
    if (rawVars !== undefined) {
      for (const name in rawVars) {
        if (!Object.is(before?.[name], rawVars[name])) {
          if (setCustomProperty(view.layoutNodePtr, name, rawVars[name])) changed = true
        }
      }
    }
    sentVars.current = rawVars
    if (changed) engine.relayout()
  })
  useLayoutEffect(() => {
    const view = input.current
    if (view === null) return
    engine.setClassName(view.layoutNodePtr, className ?? '')
    engine.relayout()
  }, [className])
  const attributeKey = JSON.stringify(attributes)
  useLayoutEffect(() => {
    const view = input.current
    if (view === null) return
    const before = sent.current
    for (const name in before) {
      if (!(name in attributes)) {
        engine.setAttribute(view.layoutNodePtr, name, undefined)
        const code = a11yKey(name)
        if (code !== undefined) accessibility.set(view, code, undefined)
      }
    }
    for (const name in attributes) {
      if (before[name] !== attributes[name]) {
        engine.setAttribute(view.layoutNodePtr, name, attributes[name])
        const code = a11yKey(name)
        if (code !== undefined) accessibility.set(view, code, attributes[name])
      }
    }
    sent.current = attributes
    const a11yFlags = flags & (Flag.Disabled | Flag.ReadOnly | Flag.Inert)
    if (a11yFlags !== sentA11yFlags.current) {
      const diff = a11yFlags ^ sentA11yFlags.current
      if ((diff & Flag.Disabled) !== 0) accessibility.set(view, A11yKey.Disabled, (a11yFlags & Flag.Disabled) !== 0 ? 'true' : undefined)
      if ((diff & Flag.ReadOnly) !== 0) accessibility.set(view, A11yKey.ReadOnly, (a11yFlags & Flag.ReadOnly) !== 0 ? 'true' : undefined)
      if ((diff & Flag.Inert) !== 0) accessibility.set(view, A11yKey.Inert, (a11yFlags & Flag.Inert) !== 0 ? 'true' : undefined)
      sentA11yFlags.current = a11yFlags
    }
    baseFlagsRef.current = flags
    const autoRtl = isAutoDir && firstStrongRtl(typeof view.text === 'string' ? view.text : (rest.defaultValue ?? ''))
    autoDirRtlRef.current = autoRtl
    engine.setFlags(view.layoutNodePtr, flags | (autoRtl ? Flag.AutoDirRtl : 0))
    tracker.setReadOnly(view, readOnlyNow)
    engine.relayout()
    // `attributes` is read through its text, `attributeKey`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [attributeKey, flags])
  useLayoutEffect(() => {
    if (!isAutoDir) return
    const view = input.current
    if (view === null) return
    const syncAutoDir = (text: string) => {
      const rtl = firstStrongRtl(text)
      if (rtl === autoDirRtlRef.current) return
      autoDirRtlRef.current = rtl
      engine.setFlags(view.layoutNodePtr, baseFlagsRef.current | (rtl ? Flag.AutoDirRtl : 0))
      engine.relayout()
    }
    const subText = view.addOnTextChangedListener((change) => syncAutoDir(change.text))
    const subLayout = view.addOnLayoutInvalidatedListener(() => {
      if (typeof view.text === 'string') syncAutoDir(view.text)
    })
    return () => {
      subText.remove()
      subLayout.remove()
    }
  }, [isAutoDir])
  // NitroUI's iOS MultilineTextInputView writes `accessibilityLabel = placeholder` when `placeholder` changes:
  // re-apply an active `aria-label` so it keeps winning over `placeholder`.
  useLayoutEffect(() => {
    if (prevPlaceholder.current === rest.placeholder) return
    prevPlaceholder.current = rest.placeholder
    const view = input.current
    const label = sent.current['aria-label']
    if (view !== null && label !== undefined) accessibility.set(view, A11yKey.Label, label)
  }, [rest.placeholder])
  const setRef = (view: TextInputRef | null) => {
    input.current = view
    if (typeof ref === 'function') ref(view)
    else if (ref != null) (ref as { current: TextInputRef | null }).current = view
  }
  // NitroUI's TextInput gives itself `height: 44` (120 multiline) through its `layout` prop, which
  // is an inline style here and would beat the class's height: with a class, CSS decides it.
  const layout = className ? { height: undefined, ...(props.layout as object | undefined) } : props.layout
  return createElement(NitroTextInput, {
    ...(props as NitroTextInputProps),
    layout,
    ref: setRef,
    // `disabled` and `inert` coordinate `isUserInteractionEnabled` / `isEnabled` natively via
    // `InteractionLock` (alongside CSS `pointer-events: none`), so NitroUI keeps the author's prop.
    // A read-only one keeps its text: an edit is answered with the text before it.
    onBeforeTextChange: readOnlyNow ? (edit) => edit.text : onBeforeTextChange,
  } as NitroTextInputProps)
}
