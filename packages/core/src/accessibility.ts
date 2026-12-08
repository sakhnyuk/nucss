import type { View } from 'nitro-ui-renderer/hybrids'
import { CssAccessibility } from './CssAccessibility.nitro'

/**
 * Numeric keys shared with iOS (`AccessibilitySpec.swift`) and Android (`AccessibilitySpec.kt`).
 * Filtering unsupported `aria-*` names here keeps them out of JSI while still letting CSS match them.
 */
export const A11yKey = {
  Role: 1,
  Label: 2,
  Description: 3,
  RoleDescription: 4,
  Hidden: 5,
  Disabled: 6,
  AriaDisabled: 7,
  Inert: 8,
  Checked: 9,
  Selected: 10,
  Pressed: 11,
  Expanded: 12,
  Busy: 13,
  Live: 14,
  Atomic: 15,
  Modal: 16,
  ValueMin: 17,
  ValueMax: 18,
  ValueNow: 19,
  ValueText: 20,
  Level: 21,
  Current: 22,
  Invalid: 23,
  Required: 24,
  ReadOnly: 25,
  AriaReadOnly: 26,
  Placeholder: 27,
} as const

const BY_NAME = new Map<string, number>([
  ['role', A11yKey.Role],
  ['aria-label', A11yKey.Label],
  ['aria-description', A11yKey.Description],
  ['aria-roledescription', A11yKey.RoleDescription],
  ['aria-hidden', A11yKey.Hidden],
  ['aria-disabled', A11yKey.AriaDisabled],
  ['aria-checked', A11yKey.Checked],
  ['aria-selected', A11yKey.Selected],
  ['aria-pressed', A11yKey.Pressed],
  ['aria-expanded', A11yKey.Expanded],
  ['aria-busy', A11yKey.Busy],
  ['aria-live', A11yKey.Live],
  ['aria-atomic', A11yKey.Atomic],
  ['aria-modal', A11yKey.Modal],
  ['aria-valuemin', A11yKey.ValueMin],
  ['aria-valuemax', A11yKey.ValueMax],
  ['aria-valuenow', A11yKey.ValueNow],
  ['aria-valuetext', A11yKey.ValueText],
  ['aria-level', A11yKey.Level],
  ['aria-current', A11yKey.Current],
  ['aria-invalid', A11yKey.Invalid],
  ['aria-required', A11yKey.Required],
  ['aria-readonly', A11yKey.AriaReadOnly],
  ['aria-placeholder', A11yKey.Placeholder],
])

/** Numeric key for a supported accessibility attribute (ASCII case-insensitive), or `undefined`. */
export function a11yKey(name: string): number | undefined {
  return BY_NAME.get(name.toLowerCase())
}

/** Where accessibility attributes go: the lazy native bridge, or a test's stand-in. */
export interface AccessibilitySink {
  set(view: object, key: number, value: string | undefined): void
}

let bridge: CssAccessibility | undefined
const getBridge = (): CssAccessibility => (bridge ??= new CssAccessibility())

/** Whether any view has had a live region active (guarding the hot text-setter path with one boolean check). */
export let hasLive = false
const liveMeta = new WeakMap<object, { live?: string; role?: string }>()

function trackLive(view: object, key: number, value: string | undefined): void {
  if (key !== A11yKey.Live && key !== A11yKey.Role) return
  let meta = liveMeta.get(view)
  if (meta === undefined) {
    if (value === undefined) return
    meta = {}
    liveMeta.set(view, meta)
  }
  const normalized = value?.trim().toLowerCase()
  if (key === A11yKey.Live) meta.live = normalized
  else meta.role = normalized
  const active =
    meta.live === 'polite' ||
    meta.live === 'assertive' ||
    (meta.live === undefined && (meta.role === 'alert' || meta.role === 'status'))
  if (active) {
    hasLive = true
  } else if (meta.live === undefined && meta.role === undefined) {
    liveMeta.delete(view)
  }
}

/** Lazy native accessibility sink shared by all nucss host components. */
export const accessibility: AccessibilitySink = {
  set(view, key, value) {
    trackLive(view, key, value)
    getBridge().set(view as View, key, value)
  },
}

/**
 * Tells iOS that a text view's text changed when at least one live region has been mounted:
 * native code walks `view` and its `superview` chain to find the nearest active live ancestor.
 */
export function notifyLiveTextChanged(view: object): void {
  if (hasLive) bridge?.notifyTextChanged(view as View)
}

/** @internal Exposed for unit tests inspecting the lazy native bridge instance. */
export function _accessibilityBridge(): CssAccessibility | undefined {
  return bridge
}
