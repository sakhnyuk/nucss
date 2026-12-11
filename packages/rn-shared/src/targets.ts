// Declarative Fabric target registry for `@nucss/rn-lite`.
//
// Lets applications register third-party Fabric components (icons, Lottie, custom native views)
// with CSS channel -> Fabric prop mappings and buffers registrations made before native bootstrap.
import type { ComponentType } from 'react'
import {
  NUC_ENTRY_SEP,
  NUC_RECORD_SEP,
  tryGetNativeRuntime,
  type NucRnRuntime,
} from './nativeRuntime.ts'

export type CssTargetChannel =
  | 'color'
  | 'tintColor'
  | 'backgroundColor'
  | 'borderColor'
  | 'opacity'
  | 'fontSize'
  | 'objectFit'

export type CssTargetComponentKind =
  | 'view'
  | 'text'
  | 'textInput'
  | 'image'
  | 'scrollView'
  | 'svg'
  | 'liquidGlass'
  | 'symbol'
  | 'switch'
  | 'activityIndicator'
  | 'pressable'
  | 'textSpan'

export interface CssTargetPropMapping {
  /** Native Fabric prop name (e.g. `'tintColor'`, `'color'`, `'onTintColor'`, `'trackColorForTrue'`). */
  prop: string
  /** Respect explicit inline prop / style key (default: `true`). */
  respectInlineProp?: boolean
  /** Inline prop or style key to check for override priority when different from `prop`. */
  inlineKey?: string
  /** Fallback CSS channel when primary channel is not present (e.g. `tintColor` -> fallback `'color'`). */
  fallbackChannel?: CssTargetChannel
  /** Write `null` when resetting a previously applied channel (default: `true`; `false` for `RNSVGSvgView` `color`). */
  resetWithNull?: boolean
}

export interface CssTargetConfig {
  /** Explicit `ComponentKind` in the Rust engine (inferred from `props` channels when omitted). */
  componentKind?: CssTargetComponentKind
  /** Mapping from CSS channels to arbitrary native Fabric props. */
  props?: Partial<Record<CssTargetChannel, string | CssTargetPropMapping>>
  /** Prevent writing `backgroundColor` (e.g. `LiquidGlassView` / `RNSVGSvgView`). */
  skipBackgroundColor?: boolean
  /** Prevent writing `opacity` / `visibility` (e.g. `LiquidGlassView` UIVisualEffectView). */
  skipOpacity?: boolean
  /** Skip standard ViewProps visuals (borders/shadows/filters/transform), writing layout + mapped props only. */
  skipStandardVisuals?: boolean
  /** Skip standard Yoga layout props (e.g. `TextSpan`). */
  skipLayout?: boolean
  /** Trigger native SVG invalidation after `color` changes (iOS `RNSVGSvgView`). */
  invalidateSvgOnColorChange?: boolean
  /** Default `respectInlineProp` for string shorthands in `props` (default: `true`). */
  respectInlineProp?: boolean
}

export const TARGET_FLAG_SKIP_BACKGROUND_COLOR = 1 << 0
export const TARGET_FLAG_SKIP_OPACITY = 1 << 1
export const TARGET_FLAG_SKIP_STANDARD_VISUALS = 1 << 2
export const TARGET_FLAG_SKIP_LAYOUT = 1 << 3
export const TARGET_FLAG_INVALIDATE_SVG_ON_COLOR = 1 << 4

const CHANNEL_CODE: Record<CssTargetChannel, number> = {
  color: 1,
  tintColor: 2,
  backgroundColor: 3,
  borderColor: 4,
  opacity: 5,
  fontSize: 6,
  objectFit: 7,
}

const KIND_CODE: Record<CssTargetComponentKind, number> = {
  view: 0,
  text: 1,
  textInput: 2,
  image: 3,
  scrollView: 4,
  svg: 5,
  liquidGlass: 6,
  symbol: 7,
  switch: 8,
  activityIndicator: 9,
  pressable: 10,
  textSpan: 11,
}

const SANITIZE_SEPS = /[\x1e\x1f]/g

function sanitizeField(text: string): string {
  return text.indexOf(NUC_RECORD_SEP) === -1 && text.indexOf(NUC_ENTRY_SEP) === -1
    ? text
    : text.replace(SANITIZE_SEPS, '')
}

interface NormalizedTargetPayload {
  componentName: string
  componentKind: number
  flags: number
  mappingsEncoded: string
}

const registeredTargets = new Map<string, NormalizedTargetPayload>()
const pendingTargetNames = new Set<string>()
const registeredInlinePropKeys = new Set<string>()

function inferComponentKind(config: CssTargetConfig): CssTargetComponentKind {
  if (config.componentKind !== undefined) {
    return config.componentKind
  }
  const props = config.props
  if (!props) return 'view'
  if (props.fontSize !== undefined) return 'text'
  if (props.tintColor !== undefined) return 'symbol'
  if (props.color !== undefined) return 'svg'
  if (props.objectFit !== undefined) return 'image'
  return 'view'
}

function normalizeTarget(componentName: string, config: CssTargetConfig): NormalizedTargetPayload {
  const kind = inferComponentKind(config)
  let flags = 0
  if (config.skipBackgroundColor === true) flags |= TARGET_FLAG_SKIP_BACKGROUND_COLOR
  if (config.skipOpacity === true) flags |= TARGET_FLAG_SKIP_OPACITY
  if (config.skipStandardVisuals === true) flags |= TARGET_FLAG_SKIP_STANDARD_VISUALS
  if (config.skipLayout === true) flags |= TARGET_FLAG_SKIP_LAYOUT
  if (config.invalidateSvgOnColorChange === true) flags |= TARGET_FLAG_INVALIDATE_SVG_ON_COLOR

  const defaultRespectInline = config.respectInlineProp !== false
  const encodedEntries: string[] = []

  if (config.props) {
    for (const channel of Object.keys(config.props) as CssTargetChannel[]) {
      const code = CHANNEL_CODE[channel]
      if (code === undefined) continue
      const entry = config.props[channel]
      if (entry === undefined) continue

      const mapping: CssTargetPropMapping =
        typeof entry === 'string'
          ? { prop: entry, respectInlineProp: defaultRespectInline }
          : entry

      const cleanProp = sanitizeField(mapping.prop.trim())
      if (cleanProp.length === 0) continue

      const respectInline = mapping.respectInlineProp ?? defaultRespectInline
      const cleanInlineKey = sanitizeField((mapping.inlineKey ?? cleanProp).trim())
      const fallbackCode =
        mapping.fallbackChannel !== undefined ? (CHANNEL_CODE[mapping.fallbackChannel] ?? 0) : 0
      const resetWithNull = mapping.resetWithNull !== false

      if (respectInline && cleanInlineKey.length > 0 && cleanInlineKey !== 'color') {
        registeredInlinePropKeys.add(cleanInlineKey)
      }

      encodedEntries.push(
        `${code}${NUC_RECORD_SEP}${cleanProp}${NUC_RECORD_SEP}${respectInline ? '1' : '0'}${NUC_RECORD_SEP}${cleanInlineKey}${NUC_RECORD_SEP}${fallbackCode}${NUC_RECORD_SEP}${resetWithNull ? '1' : '0'}`,
      )
    }
  }

  return {
    componentName,
    componentKind: KIND_CODE[kind],
    flags,
    mappingsEncoded: encodedEntries.join(NUC_ENTRY_SEP),
  }
}

/**
 * Registers a native Fabric component (or list of component names) with declarative CSS channel
 * mappings and flags. Safe to call before `bootstrapRnLite()` — registrations are buffered and
 * flushed automatically once `global.__nucRn.registerTarget` is installed.
 *
 * Also accepts React component references (used by `@nucss/rn-lite/web` for `react-native-web`
 * target registration) and safely ignores them on native so cross-platform modules need no
 * platform split to call `registerCssTarget`.
 */
export function registerCssTarget(
  componentNameOrNames: string | readonly string[],
  config: CssTargetConfig,
): void
export function registerCssTarget(
  componentOrComponents: ComponentType<any> | readonly ComponentType<any>[],
  config?: CssTargetConfig,
): void
export function registerCssTarget(
  target: string | ComponentType<any> | readonly (string | ComponentType<any>)[],
  config?: CssTargetConfig,
): void {
  const entries = Array.isArray(target) ? target : [target]
  const runtime = tryGetNativeRuntime()
  const nativeRegister = runtime?.registerTarget

  for (const entry of entries) {
    if (typeof entry !== 'string') continue
    if (config === undefined) continue
    const name = entry.trim()
    if (name.length === 0) continue
    const payload = normalizeTarget(name, config)
    registeredTargets.set(name, payload)

    if (typeof nativeRegister === 'function') {
      nativeRegister.call(
        runtime,
        payload.componentName,
        payload.componentKind,
        payload.flags,
        payload.mappingsEncoded,
      )
      pendingTargetNames.delete(name)
    } else {
      pendingTargetNames.add(name)
    }
  }
}

/**
 * Flushes any buffered `registerCssTarget()` registrations to the native runtime.
 * Called automatically by `bootstrapRnLite()`.
 */
export function flushPendingCssTargets(runtimeOverride?: NucRnRuntime): number {
  const runtime = runtimeOverride ?? tryGetNativeRuntime()
  const nativeRegister = runtime?.registerTarget
  if (typeof nativeRegister !== 'function' || pendingTargetNames.size === 0) {
    return 0
  }

  let flushed = 0
  for (const name of [...pendingTargetNames]) {
    const payload = registeredTargets.get(name)
    if (payload !== undefined) {
      nativeRegister.call(
        runtime,
        payload.componentName,
        payload.componentKind,
        payload.flags,
        payload.mappingsEncoded,
      )
      flushed += 1
    }
    pendingTargetNames.delete(name)
  }
  return flushed
}

/** Returns `true` if any custom target has registered an inline prop key for override tracking. */
export function hasRegisteredTargetInlineProps(): boolean {
  return registeredInlinePropKeys.size > 0
}

/** Returns whether `key` was registered as an inline prop key by `registerCssTarget()`. */
export function isRegisteredTargetInlineProp(key: string): boolean {
  return registeredInlinePropKeys.size > 0 && registeredInlinePropKeys.has(key)
}

/** Resets in-memory target registration state (for tests). */
export function resetCssTargetsForTest(): void {
  registeredTargets.clear()
  pendingTargetNames.clear()
  registeredInlinePropKeys.clear()
}
