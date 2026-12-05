import type { AriaAttributes } from 'react'

/** A `data-*` attribute, as React DOM takes it: a string, a number or a boolean (written `"true"` / `"false"`). */
export type DataAttributes = {
  [name: `data-${string}`]: string | number | boolean | null | undefined
}

/**
 * The attributes CSS can read on every component, as on the web: `data-*`, `aria-*` (React's own types) and
 * `inert`. `aria-*` are attributes for selectors (`[aria-checked="true"]`, Tailwind's `aria-checked:`); they don't
 * reach the platform's accessibility yet.
 */
export type AttributeProps = DataAttributes &
  AriaAttributes & {
    /** `[inert]` and Tailwind's `inert:` match it; the element still takes touches and focus (not applied yet). */
    inert?: boolean
  }

/**
 * `disabled`, as a form control has it: `:disabled` / `:enabled` apply to an element given the prop at all (as to a
 * `<button>`; without it a `View` is a `<div>`, neither), and a disabled one takes no presses of its own.
 */
export type DisabledProps = {
  disabled?: boolean
}

/** The engine's node flags (`nuc_node_set_flags`). */
export const Flag = {
  /** The element takes `disabled`: `:enabled` / `:disabled` apply. */
  Control: 1,
  Disabled: 2,
  ReadOnly: 4,
  Inert: 8,
} as const

/** Where attributes and flags go: the engine (`CssEngine`), or a test's stand-in. */
export interface AttributeSink {
  setAttribute(layoutNodePtr: number, name: string, value?: string): void
  setFlags(layoutNodePtr: number, flags: number): void
}

/** Whether a prop is an attribute CSS reads (`data-*`, `aria-*`). */
export function isAttribute(name: string): boolean {
  return name.startsWith('data-') || name.startsWith('aria-')
}

/**
 * An attribute's value as React DOM writes it: a string as it is, a number or a boolean as its text (`"true"`,
 * `"false"`); `null` and `undefined` remove the attribute.
 */
export function attributeValue(value: unknown): string | undefined {
  if (value === null || value === undefined) return undefined
  return typeof value === 'string' ? value : String(value)
}

type View = { layoutNodePtr: number }
type Setter = (view: View, value: unknown, previous?: unknown) => void

const flagsOf = new WeakMap<object, number>()

/** The flags last given to a view. */
export function viewFlags(view: object): number {
  return flagsOf.get(view) ?? 0
}

/** Sets (`on`) or clears the flag `bits` of a view, and tells the sink when they changed. */
export function setViewFlags(sink: AttributeSink, view: View, bits: number, on: boolean): void {
  replaceViewFlags(sink, view, bits, on ? bits : 0)
}

/** Replaces the flags `mask` of a view with `bits`, and tells the sink when they changed. */
export function replaceViewFlags(sink: AttributeSink, view: View, mask: number, bits: number): void {
  const before = viewFlags(view)
  const after = (before & ~mask) | (bits & mask)
  if (after === before) return
  flagsOf.set(view, after)
  sink.setFlags(view.layoutNodePtr, after)
}

/** A `disabled` prop's flags: a control when the prop is given at all, disabled when it is `true`. */
export function disabledFlags(value: unknown): number {
  return (value === undefined ? 0 : Flag.Control) | (value === true ? Flag.Disabled : 0)
}

/**
 * A component's prop setters that also take every `data-*` and `aria-*` prop, and `inert`. NitroUI applies a prop
 * by looking its setter up by name in the object `registerView` was given (`propSetters[key]`); a name it doesn't
 * find there has no setter. These setters' prototype answers for attribute names only, so a prop that has a setter
 * of its own never reaches it, and a view without attributes runs nothing more. `children` is an own `undefined`:
 * the commonest prop without a setter doesn't reach the prototype either.
 */
export function withAttributes<S extends object>(setters: S, sink: AttributeSink): S {
  const made = new Map<string, Setter>()
  const fallback = new Proxy(
    {},
    {
      get(_target, key) {
        if (typeof key !== 'string' || !isAttribute(key)) return undefined
        let setter = made.get(key)
        if (setter === undefined) {
          setter = (view, value) => sink.setAttribute(view.layoutNodePtr, key, attributeValue(value))
          made.set(key, setter)
        }
        return setter
      },
    },
  )
  const own: PropertyDescriptorMap = {
    children: { value: undefined, enumerable: false },
    inert: {
      value: ((view, value) => setViewFlags(sink, view, Flag.Inert, value === true)) satisfies Setter,
      enumerable: true,
    },
    ...Object.getOwnPropertyDescriptors(setters),
  }
  return Object.create(fallback, own) as S
}

/**
 * The `disabled` and `gestureRecognizers` setters of a component that can be disabled. `disabled` is a control's
 * state for CSS (`:disabled`, `:enabled`, `[disabled]`); while it is true the view's own gesture recognizers are
 * detached (`attach` with none) and the author's last list is kept, so that it comes back when the view is enabled
 * again, even if the author changed it meanwhile. A disabled `<button>` takes no clicks of its own; its children keep
 * theirs (Chrome 158).
 */
export function controlSetters<V extends View, G>(sink: AttributeSink, attach: (view: V, value: G[] | undefined) => void) {
  const author = new WeakMap<object, G[] | undefined>()
  const apply = (view: V) => {
    if (!author.has(view)) return
    attach(view, (viewFlags(view) & Flag.Disabled) !== 0 ? [] : author.get(view))
  }
  return {
    gestureRecognizers(view: V, value: G[] | undefined) {
      author.set(view, value)
      apply(view)
    },
    disabled(view: V, value: boolean | undefined) {
      replaceViewFlags(sink, view, Flag.Control | Flag.Disabled, disabledFlags(value))
      apply(view)
    },
  }
}
