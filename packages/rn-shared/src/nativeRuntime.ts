// Typed JSI contract for `global.__nucRn` — shared source of truth between `@nucss/rn-lite` JS
// and the native C++20 Fabric runtime.

export const NUC_RN_JSI_ABI_VERSION = 1

/** ASCII Record Separator (0x1e): separates key from value inside encoded attribute/var payloads. */
export const NUC_RECORD_SEP = '\x1e'

/** ASCII Unit Separator (0x1f): separates key-value entries inside encoded attribute/var payloads. */
export const NUC_ENTRY_SEP = '\x1f'

export const NucInlineFlag = {
  None: 0,
  /** Explicit non-`currentColor` `color` prop or `style.color` (preserves baseline on `<Text>` & `RNSVGSvgView*`). */
  ExplicitColor: 1 << 0,
  /** React passed an inline `style` prop (signals native Fabric layer to preserve baseline React props). */
  HasInlineStyle: 1 << 1,
  /** `disabled` prop was provided (marks node as a control for `:enabled`/`:disabled`). */
  HasDisabledProp: 1 << 2,
  /** `disabled={true}` was provided. */
  Disabled: 1 << 3,
  /** `inert={true}` was provided. */
  Inert: 1 << 4,
  /* === rn-targets-states === */
  /** Control is checked (`Switch value={true}`, `aria-checked="true"`, `accessibilityState.checked`). */
  Checked: 1 << 5,
  /** Control is invalid (`aria-invalid="true"|"grammar"|"spelling"`). */
  Invalid: 1 << 6,
  /** Control provides `onValueChange` / `onChange`, enabling optimistic `:checked` on native Switch events. */
  HasChangeHandler: 1 << 7,
  /* === /rn-targets-states === */
  /** Initial createNode payload contained solely nucss metadata keys (eligible for mount Props dedup). */
  PristinePureHostProps: 1 << 8,
  /** Initial createNode payload contained solely nucss metadata + RN default `<Text>` keys (exact signature in bits 10..15). */
  PristineDefaultTextProps: 1 << 9,
  /** Bit shift for the 6-bit RN default `<Text>` prop signature (bits 10..15). */
  PristineTextSigShift: 10,
  /**
   * The node's inline style keys were derived from its Fabric props, because `@nucss/rn-lite`'s JSX runtime did not
   * see the element (code compiled with another JSX runtime). Updates send `~+key,-key` changes to those keys.
   */
  DerivedInlineKeys: 1 << 16,
} as const

/** Prefix of an `inlineStyleKeys` value that changes derived keys (`~+key,-key`) instead of replacing them. */
export const NUC_INLINE_KEYS_DELTA_PREFIX = '~'

export type NucInlineFlagBits = number

export interface NucRnEnvironment {
  width: number
  height: number
  scale: number
  fontScale: number
  colorScheme: 'light' | 'dark'
}

export interface NucRnCommitMetrics {
  commitIndex: number
  surfaceId: number
  totalNodes: number
  visitedNodes: number
  skippedSubtrees: number
  changedNodes: number
  propsCloned: number
  fastPathCloned: number
  totalUs: number
  diffWalkUs: number
  engineUs: number
  cloneUs: number
  wasSkippedFastPath: boolean
}

export interface NucRnRuntimeMetrics {
  abiVersion: number
  ruleCount: number
  surfaceCount: number
  nodeCount: number
  metaCount: number
  lastCommits: NucRnCommitMetrics[]
}

export interface NucRnMotionMetrics {
  activeNodes: number
  wakeMode: number
  totalTicks: number
  visualFrames: number
  layoutFrames: number
  finalSyncs: number
  eventsDispatched: number
}

/**
 * How a `<CssView>` (`@nucss/rn`) stands in the newest committed shadow tree. Diagnostic only.
 *
 * - `hasState`: the node holds a `CssViewState` (`false` until CssPaint, CssMotion, or Taffy needs one).
 * - `yogaPassthrough` / `islandRoot`: laid out by Yoga, or the root of a Taffy island.
 * - `yogaBlock`: a Yoga-passthrough `display: block` / `flow-root` container.
 * - `nativePaint`: painted through React Native's view props, not CssPaint.
 * - `formsView`: Fabric keeps a host view for it (not flattened).
 */
export interface NucRnCssViewInspection {
  hasState: boolean
  yogaPassthrough: boolean
  yogaBlock: boolean
  nativePaint: boolean
  islandRoot: boolean
  formsView: boolean
}

/** What `inspectNode(tag)` reports about a committed node. Diagnostic only. */
export interface NucRnNodeInspection {
  found: boolean
  tag: number
  surfaceId: number
  componentName: string
  className: string
  inlineStyleKeys: string
  inlineFlags: number
  shadowNativeId: string
  platformNativeId: string | null
  presentLayoutMask: number
  presentVisualMask: number
  presentTextMask: number
  appliedVisualMask: number
  watchedStates: number
  backgroundColor: number
  color: number
  tintColor: number
  forcedNonCollapsable: boolean
  firstSeenCommit: number
  firstStyledCommit: number
  /** `null` unless the node is a `<CssView>` in the newest committed tree (`@nucss/rn` only). */
  cssView: NucRnCssViewInspection | null
}

export interface NucRnRuntime {
  readonly abiVersion: number
  registerStyles(bytesOrBase64: Uint8Array | string, aliases?: Record<string, string[]>): boolean
  /**
   * Binds B1 metadata to a specific Fabric `ShadowNode` revision.
   *
   * - `tag` / `surfaceId`: known directly on `createNode` (`0` on `cloneNode*`, where native reads them from `shadowNodeWrapper`).
   * - `revision`: monotonic JS sequence number (tie-breaker / diagnostic handle).
   * - `shadowNodeWrapper`: JSI `ShadowNodeWrapper` returned by Fabric `createNode` / `cloneNodeWithNew*`
   *   (authoritative source of `ShadowNode*`, `tag`, and `surfaceId` on native; `null` in JS unit tests).
   * - `className`: `null` = unchanged (on update) or absent (on create); `""` = cleared.
   * - `attrsEncoded` / `inlineVarsEncoded`: flat `\x1f`-separated `key\x1evalue` strings (`null` = unchanged/absent, `""` = cleared).
   * - `inlineFlags`: bitmask of `NucInlineFlag` (`-1` on partial update when unchanged).
   * - `inlineStyleKeys`: comma-separated explicit RN inline style keys (e.g. `"backgroundColor,color"`; `null` = unchanged/absent, `""` = cleared).
   *   `~+key,-key` changes the keys of a node flagged `DerivedInlineKeys` (or of a node with no metadata yet).
   */
  setNodeMeta(
    tag: number,
    surfaceId: number,
    revision: number,
    shadowNodeWrapper: unknown,
    className: string | null,
    attrsEncoded: string | null,
    inlineVarsEncoded: string | null,
    inlineFlags: number,
    inlineStyleKeys: string | null,
  ): void
  /**
   * Batched fast-path registration of pure `className` + `inlineFlags` metadata with interned
   * `classId` dictionary synchronization. Pass `expectedBaseClassId = -1` to atomically replace
   * the native class table during recovery. Returns `false` when `expectedBaseClassId` does not
   * match the native table size (e.g. after native session reset) so JS can re-sync and retry.
   */
  setNodeMetaBatch?(
    expectedBaseClassId: number,
    newClasses: readonly string[] | null,
    baseRevision: number,
    count: number,
    wrappers: readonly unknown[],
    packedInts: Int32Array,
  ): boolean
  inspectNode?(tag: number, surfaceId?: number): NucRnNodeInspection | null
  setRootAttr(key: string, value: string | null): void
  setEnvironment(env: NucRnEnvironment): void
  setSafeAreaInsets(top: number, right: number, bottom: number, left: number): void
  getMetrics(): NucRnRuntimeMetrics
  resetMetrics?(): void
  setDisableSkip?(disable: boolean): boolean
  registerTarget?(
    componentName: string,
    componentKind: number,
    flags: number,
    mappingsEncoded: string,
  ): boolean
  setRootClasses?(classes: string): void
  setRootVar?(name: string, value: string | null): boolean
  getVar?(name: string, targetOrTag?: unknown, surfaceId?: number): string | number | undefined
  setColorRoles?(dark: boolean, roles: Uint32Array | readonly number[]): boolean
  setAccessibility?(reducedMotion: boolean | null, highContrast: boolean | null): void
  isDark?(): boolean
  setValuesListenerActive?(active: boolean): void
  getValuesVersion?(): { root: number; tree: number }
  setNodeMotionEvents?(
    tag: number,
    surfaceId: number,
    shadowNodeWrapper: unknown,
    eventMask: number,
  ): { surfaceId: number; tag: number } | null
  setMotionEventsListenerActive?(active: boolean): void
  resetMotion?(targetOrTag: unknown, surfaceIdOrSubtree?: number | boolean, subtree?: boolean): boolean
  getMotionMetrics?(): NucRnMotionMetrics
}

declare global {
  var __nucRn: NucRnRuntime | undefined
}

const SANITIZE_SEPS = /[\x1e\x1f]/g

function sanitizeSegment(text: string): string {
  return text.indexOf(NUC_RECORD_SEP) === -1 && text.indexOf(NUC_ENTRY_SEP) === -1
    ? text
    : text.replace(SANITIZE_SEPS, '')
}

/** Encodes a flat string map as `key\x1evalue` entries joined by `\x1f`. Returns `""` for an empty map. */
export function encodeFlatMap(entries: Record<string, string>): string {
  let out = ''
  for (const key in entries) {
    const value = entries[key]
    if (value === undefined) continue
    const cleanKey = sanitizeSegment(key)
    if (cleanKey.length === 0) continue
    if (out.length > 0) out += NUC_ENTRY_SEP
    out += `${cleanKey}${NUC_RECORD_SEP}${sanitizeSegment(value)}`
  }
  return out
}

/** Decodes a flat `\x1f`/`\x1e` string payload back into a key-value record. */
export function decodeFlatMap(encoded: string | null | undefined): Record<string, string> {
  const out: Record<string, string> = {}
  if (!encoded) return out
  let start = 0
  while (start <= encoded.length) {
    const nextEntry = encoded.indexOf(NUC_ENTRY_SEP, start)
    const end = nextEntry === -1 ? encoded.length : nextEntry
    if (end > start) {
      const sep = encoded.indexOf(NUC_RECORD_SEP, start)
      if (sep !== -1 && sep < end) {
        const key = encoded.slice(start, sep)
        const value = encoded.slice(sep + 1, end)
        if (key.length > 0) out[key] = value
      }
    }
    if (nextEntry === -1) break
    start = nextEntry + 1
  }
  return out
}

let activePackageName = '@nucss/rn-lite'

/** Configures the active package name used in runtime diagnostics (`'@nucss/rn-lite'` or `'@nucss/rn'`). */
export function setNucssPackageName(name: string): void {
  if (name.length > 0) activePackageName = name
}

/** Returns the active package name used in runtime diagnostics. */
export function getNucssPackageName(): string {
  return activePackageName
}

let warnedMissingRuntime = false

const NOOP_RUNTIME: NucRnRuntime = {
  abiVersion: NUC_RN_JSI_ABI_VERSION,
  registerStyles: () => false,
  setNodeMeta: () => {},
  setRootAttr: () => {},
  setEnvironment: () => {},
  setSafeAreaInsets: () => {},
  getMetrics: () => ({
    abiVersion: NUC_RN_JSI_ABI_VERSION,
    ruleCount: 0,
    surfaceCount: 0,
    nodeCount: 0,
    metaCount: 0,
    lastCommits: [],
  }),
  /* === rn-js-api === */
  setRootClasses: () => {},
  setRootVar: () => false,
  getVar: () => undefined,
  setColorRoles: () => false,
  setAccessibility: () => {},
  isDark: () => false,
  setValuesListenerActive: () => {},
  getValuesVersion: () => ({ root: 0, tree: 0 }),
  setNodeMotionEvents: () => null,
  setMotionEventsListenerActive: () => {},
  resetMotion: () => false,
  getMotionMetrics: () => ({
    activeNodes: 0,
    wakeMode: 0,
    totalTicks: 0,
    visualFrames: 0,
    layoutFrames: 0,
    finalSyncs: 0,
    eventsDispatched: 0,
  }),
  /* === /rn-js-api === */
}

function isDev(): boolean {
  return (globalThis as { __DEV__?: boolean }).__DEV__ === true
}

type PendingNodeMetaFlusher = () => void

let pendingNodeMetaFlusher: PendingNodeMetaFlusher | undefined

/** Registers the internal flush callback used before synchronous tree-reading/mutating JSI calls. */
export function setPendingNodeMetaFlusher(flusher: PendingNodeMetaFlusher | undefined): void {
  pendingNodeMetaFlusher = flusher
}

/** Flushes any queued node metadata batch to native synchronously. */
export function flushPendingNodeMeta(): void {
  pendingNodeMetaFlusher?.()
}

// Synchronous JSI methods that either trigger a Fabric commit or read node/surface metadata and
// therefore flush pending batched metadata before invoking native. `isDark` and `:root`-scoped
// `getVar(name)` are intentionally excluded so reading them during render never splits a batch.
const FLUSH_BEFORE_CALL_METHODS: ReadonlySet<string | symbol> = new Set([
  'inspectNode',
  'getMetrics',
  'resetMotion',
  'setNodeMotionEvents',
  'setRootClasses',
  'setRootVar',
  'setRootAttr',
])

let cachedSafetyRaw: NucRnRuntime | undefined
let cachedSafetyProxy: NucRnRuntime | undefined
let cachedNonBatchRaw: NucRnRuntime | undefined

function getSafetyFlushRuntime(raw: NucRnRuntime): NucRnRuntime {
  if (raw === cachedSafetyRaw && cachedSafetyProxy !== undefined) {
    return cachedSafetyProxy
  }
  if (raw === cachedNonBatchRaw) {
    return raw
  }
  if (typeof raw.setNodeMetaBatch !== 'function') {
    cachedNonBatchRaw = raw
    return raw
  }
  // Cache wrappers strictly by property name: JSI `HostObject::get` allocates a fresh HostFunction
  // on every property read, so checking function identity would miss on every access.
  const wrappedMethods = new Map<string | symbol, (...args: unknown[]) => unknown>()
  const proxy = new Proxy(raw, {
    get(target, prop, receiver) {
      if (prop === 'getVar' || FLUSH_BEFORE_CALL_METHODS.has(prop)) {
        const cached = wrappedMethods.get(prop)
        if (cached !== undefined) {
          return cached
        }
        const value = Reflect.get(target, prop, receiver)
        if (typeof value !== 'function') {
          return value
        }
        const wrappedFn =
          prop === 'getVar'
            ? function wrappedGetVar(...args: unknown[]) {
                // Only element-scoped queries (`getVar(name, target, ...)`) touch node state;
                // `:root` queries (`args.length < 2 || args[1] === undefined`) never depend on
                // pending node meta.
                if (args.length >= 2 && args[1] !== undefined) {
                  pendingNodeMetaFlusher?.()
                }
                const fn = Reflect.get(target, 'getVar', target)
                return typeof fn === 'function'
                  ? (fn as (...a: unknown[]) => unknown).apply(target, args)
                  : undefined
              }
            : function wrappedFlushCall(...args: unknown[]) {
                pendingNodeMetaFlusher?.()
                const fn = Reflect.get(target, prop, target)
                return typeof fn === 'function'
                  ? (fn as (...a: unknown[]) => unknown).apply(target, args)
                  : undefined
              }
        wrappedMethods.set(prop, wrappedFn)
        return wrappedFn
      }
      return Reflect.get(target, prop, receiver)
    },
  })
  cachedSafetyRaw = raw
  cachedSafetyProxy = proxy
  return proxy
}

/**
 * Returns the raw installed native JSI runtime (`global.__nucRn`) without safety-flush wrapping.
 * Used internally by the Fabric `createNode`/`cloneNode*` hot path.
 */
export function tryGetNativeRuntimeRaw(): NucRnRuntime | undefined {
  return globalThis.__nucRn
}

/** Returns the installed native JSI runtime (`global.__nucRn`), or `undefined` if not linked/installed. */
export function tryGetNativeRuntime(): NucRnRuntime | undefined {
  const raw = globalThis.__nucRn
  return raw === undefined ? undefined : getSafetyFlushRuntime(raw)
}

/**
 * Returns the installed native JSI runtime (`global.__nucRn`), falling back to a safe no-op
 * implementation when running in Jest, Node, or before native installation.
 */
export function getNativeRuntime(): NucRnRuntime {
  const raw = globalThis.__nucRn
  if (raw !== undefined) return getSafetyFlushRuntime(raw)
  if (isDev() && !warnedMissingRuntime) {
    warnedMissingRuntime = true
    console.warn(
      `[${activePackageName}] global.__nucRn is not installed. Ensure the native module is linked and built with React Native New Architecture (Fabric).`,
    )
  }
  return NOOP_RUNTIME
}

/** Resets one-time dev warning state (for tests). */
export function resetMissingRuntimeWarning(): void {
  warnedMissingRuntime = false
}

/* === rn-js-api === */
type RootValuesNotifier = () => void

let rootValuesNotifier: RootValuesNotifier | undefined

/** Registers the internal JS root-values listener callback (called by `values.ts`). */
export function setJsRootValuesNotifier(notifier: RootValuesNotifier | undefined): void {
  rootValuesNotifier = notifier
}

/** Notifies JS value subscribers after a JS-originated root/env/sheet mutation. */
export function notifyJsRootValuesChanged(): void {
  rootValuesNotifier?.()
}
/* === /rn-js-api === */
