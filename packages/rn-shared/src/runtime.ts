// B1 runtime installer for `@nucss/rn-lite` on React Native Fabric (0.82–0.89+).
//
// Installs before `ReactFabric` caches `fabricUIManager` methods:
// 1. Extends `ReactNativeViewConfigRegistry.{get, register}` to whitelist `className` and
//    internal `@nucss/rn-lite` metadata props without touching `nativeID`.
// 2. Wraps `rpi.fabricUIManager.{createNode, cloneNodeWithNewProps, cloneNodeWithNewChildrenAndProps}`
//    (without mutating `global.nativeFabricUIManager`), calling the original Fabric method FIRST
//    and then binding B1 metadata to the returned `ShadowNodeWrapper` via `global.__nucRn.setNodeMeta`.
// 3. Guards against Fast Refresh double-wrapping via `Symbol.for('nucss.rnLite.b1Installed')`.
import {
  bindNodeMotionEvents,
  MOTION_EVENT_PROP_KEYS,
  type MotionHandlerPatch,
} from './motionEvents.ts'
import {
  NUC_ENTRY_SEP,
  NUC_INLINE_KEYS_DELTA_PREFIX,
  NucInlineFlag,
  setPendingNodeMetaFlusher,
  tryGetNativeRuntimeRaw,
  type NucRnRuntime,
} from './nativeRuntime.ts'
import * as privateInterfaceTarget from './privateInterfaceTarget.ts'
import {
  resolveRnPrivateInterface,
  type ModuleLoader,
  type RnFabricUIManager,
  type RnPrivateInterface,
  type RnViewConfig,
} from './privateInterface.ts'
import {
  NUC_ATTRS_PROP,
  NUC_INLINE_FLAGS_PROP,
  NUC_INLINE_KEYS_PROP,
  NUC_STYLE_CLASS_PROP,
  NUC_STYLE_INLINE_FLAGS_PROP,
  NUC_STYLE_INLINE_KEYS_PROP,
  NUC_STYLE_VARS_PROP,
  NUC_VARS_PROP,
} from './props.ts'

/** Idempotency marker stored on patched Fabric / registry objects across Fast Refresh reloads. */
export const B1_INSTALLED_SYMBOL = Symbol.for('nucss.rnLite.b1Installed')

const B1_PATCHED_OBJECTS_SYMBOL = Symbol.for('nucss.rnLite.b1PatchedObjects')

function getPatchedObjects(): WeakSet<object> {
  const g = globalThis as Record<symbol, WeakSet<object> | undefined>
  let set = g[B1_PATCHED_OBJECTS_SYMBOL]
  if (set === undefined) {
    set = new WeakSet<object>()
    g[B1_PATCHED_OBJECTS_SYMBOL] = set
  }
  return set
}

function isPatchedObject(obj: object): boolean {
  if ((obj as Record<symbol, unknown>)[B1_INSTALLED_SYMBOL] === true) {
    return true
  }
  return getPatchedObjects().has(obj)
}

function markPatchedObject(obj: object): void {
  getPatchedObjects().add(obj)
  if (Object.isExtensible(obj)) {
    try {
      Object.defineProperty(obj, B1_INSTALLED_SYMBOL, {
        value: true,
        configurable: true,
        enumerable: false,
        writable: false,
      })
    } catch {
      // WeakSet already tracks non-extensible / exotic / proxy objects.
    }
  }
}

function replaceMethod(obj: object, key: string, value: unknown): void {
  const desc = Object.getOwnPropertyDescriptor(obj, key)
  if (desc && !desc.configurable) {
    if (desc.writable) {
      ;(obj as Record<string, unknown>)[key] = value
    }
    return
  }
  Object.defineProperty(obj, key, {
    configurable: true,
    writable: true,
    value,
  })
}

const VALID_NUC_ATTRIBUTES = [
  'className',
  NUC_ATTRS_PROP,
  NUC_VARS_PROP,
  NUC_INLINE_FLAGS_PROP,
  NUC_INLINE_KEYS_PROP,
] as const

// CustomAttributeConfiguration for CSS motion event props: preserves function identity during
// `ReactNativeAttributePayload.{create,diff}` instead of coercing callbacks to `true`, while
// `stripMotionPayload()` removes them before `origCreateNode` / `origClone*` so zero JS functions
// ever reach Fabric `RawProps`.
const MOTION_EVENT_ATTR_CONFIG = Object.freeze({
  diff: (prev: unknown, next: unknown): boolean => prev !== next,
  process: (val: unknown): unknown => val,
})

const MOTION_EVENT_PROP_SET: ReadonlySet<string> = new Set<string>(MOTION_EVENT_PROP_KEYS)

const VALID_NUC_STYLE_ATTRIBUTES = [
  NUC_STYLE_CLASS_PROP,
  NUC_STYLE_VARS_PROP,
  NUC_STYLE_INLINE_FLAGS_PROP,
  NUC_STYLE_INLINE_KEYS_PROP,
] as const

const NUC_PAYLOAD_KEY_SET: ReadonlySet<string> = new Set([
  ...VALID_NUC_ATTRIBUTES,
  ...VALID_NUC_STYLE_ATTRIBUTES,
])

/**
 * Strips `className` and `__nuc*` keys from `createNode` payloads before calling Fabric so
 * pure-nucss nodes pass `null` and share `ConcreteComponentDescriptor::defaultSharedProps()`.
 * Requires `(Tag, const Props*)` keying in native `NucRnRegistry::pendingMetaByProps`.
 */
const DEFAULT_STRIP_NUC_PROPS_ON_CREATE = true

export interface InstallRuntimeOptions {
  /** Inject a mock private interface directly (for unit tests). */
  privateInterface?: RnPrivateInterface
  /** Custom module loader used when resolving React Native's private interface (for unit tests). */
  loader?: ModuleLoader
  /** Inject a runtime sink instead of reading `global.__nucRn` dynamically (for unit tests). */
  runtime?: NucRnRuntime
  /** Strip `className` and `__nuc*` keys from `createNode` payloads forwarded to Fabric. */
  stripNucPropsOnCreate?: boolean
}

const MAX_CLASS_TABLE = 8192
const BATCH_FLUSH_THRESHOLD = 4096
const INITIAL_BATCH_CAPACITY = 256
const INTS_PER_BATCH_ITEM = 4

let jsRevisionCounter = 0
let cachedMetaRuntime: NucRnRuntime | undefined
let cachedSetNodeMetaFn: NucRnRuntime['setNodeMeta'] | undefined

let batchRuntime: NucRnRuntime | undefined
let cachedSetNodeMetaBatchFn: NucRnRuntime['setNodeMetaBatch'] | undefined
const classIdByString = new Map<string, number>()
const idToClassName: string[] = []
const pendingNewClasses: string[] = []
let syncedClassCount = 0

const batchWrappers: unknown[] = []
let batchPackedInts = new Int32Array(INITIAL_BATCH_CAPACITY * INTS_PER_BATCH_ITEM)
let batchCount = 0
let batchBaseRevision = 0
let microtaskScheduled = false
let isFlushingBatch = false

function getCachedSetNodeMeta(runtime: NucRnRuntime): NucRnRuntime['setNodeMeta'] {
  if (runtime !== cachedMetaRuntime) {
    cachedMetaRuntime = runtime
    cachedSetNodeMetaFn = runtime.setNodeMeta
  }
  return cachedSetNodeMetaFn!
}

function scheduleBatchMicrotask(): void {
  if (microtaskScheduled) return
  microtaskScheduled = true
  const run = () => {
    microtaskScheduled = false
    if (batchCount > 0) {
      flushPendingNodeMeta(batchRuntime)
    }
  }
  if (typeof queueMicrotask === 'function') {
    queueMicrotask(run)
  } else {
    Promise.resolve().then(run)
  }
}

function resetClassTable(): void {
  classIdByString.clear()
  idToClassName.length = 0
  pendingNewClasses.length = 0
  syncedClassCount = 0
}

function syncBatchRuntime(runtime: NucRnRuntime): NucRnRuntime['setNodeMetaBatch'] | undefined {
  if (runtime !== batchRuntime) {
    if (batchCount > 0 && batchRuntime !== undefined) {
      flushPendingNodeMeta(batchRuntime)
    }
    batchRuntime = runtime
    cachedSetNodeMetaBatchFn = runtime.setNodeMetaBatch
    resetClassTable()
  }
  return cachedSetNodeMetaBatchFn
}

function ensurePackedCapacity(nextCount: number): void {
  const needed = nextCount * INTS_PER_BATCH_ITEM
  if (needed <= batchPackedInts.length) return
  let nextCap = batchPackedInts.length
  const maxCap = BATCH_FLUSH_THRESHOLD * INTS_PER_BATCH_ITEM
  while (nextCap < needed && nextCap < maxCap) {
    nextCap *= 2
  }
  if (nextCap < needed) {
    nextCap = needed
  }
  const nextBuf = new Int32Array(nextCap)
  nextBuf.set(batchPackedInts.subarray(0, batchCount * INTS_PER_BATCH_ITEM))
  batchPackedInts = nextBuf
}

function dispatchBatchViaDirectFallback(
  target: NucRnRuntime,
  count: number,
  baseRev: number,
  classTable: readonly string[],
): void {
  const setMeta = getCachedSetNodeMeta(target)
  for (let i = 0; i < count; i += 1) {
    const off = i * INTS_PER_BATCH_ITEM
    const cid = batchPackedInts[off + 2]!
    setMeta(
      batchPackedInts[off]!,
      batchPackedInts[off + 1]!,
      baseRev + i,
      batchWrappers[i],
      cid > 0 ? (classTable[cid - 1] ?? null) : null,
      null,
      null,
      batchPackedInts[off + 3]!,
      null,
    )
  }
}

/**
 * Synchronously flushes any queued pure `createNode` metadata batch to native `setNodeMetaBatch`.
 * Self-heals transparently if native's class dictionary diverged (`expectedBaseClassId = -1`
 * replace), and falls back to direct `setNodeMeta` if the batch call is unavailable, rejects after
 * retry, or throws.
 */
export function flushPendingNodeMeta(runtime?: NucRnRuntime): void {
  if (batchCount === 0 || isFlushingBatch) return
  const count = batchCount
  const baseRev = batchBaseRevision
  const target = batchRuntime ?? runtime
  isFlushingBatch = true
  try {
    if (target === undefined) {
      return
    }
    const batchFn = target === batchRuntime ? cachedSetNodeMetaBatchFn : target.setNodeMetaBatch
    if (typeof batchFn === 'function') {
      const newClasses = pendingNewClasses.length > 0 ? pendingNewClasses.slice() : null
      let ok = false
      let threw = false
      try {
        ok = batchFn(syncedClassCount, newClasses, baseRev, count, batchWrappers, batchPackedInts)
      } catch {
        threw = true
      }
      if (ok) {
        syncedClassCount = idToClassName.length
        pendingNewClasses.length = 0
        return
      }
      if (threw) {
        const fallbackClasses = idToClassName.slice()
        resetClassTable()
        dispatchBatchViaDirectFallback(target, count, baseRev, fallbackClasses)
        return
      }

      // Native rejected `expectedBaseClassId` (e.g. Fast Refresh / session reset / stale native
      // table): re-compact only the classes referenced by this batch and replace the native table
      // atomically with `expectedBaseClassId = -1`.
      const prevClasses = idToClassName.slice()
      resetClassTable()
      for (let i = 0; i < count; i += 1) {
        const off = i * INTS_PER_BATCH_ITEM
        const oldCid = batchPackedInts[off + 2]!
        if (oldCid <= 0) continue
        const cls = prevClasses[oldCid - 1]
        if (cls === undefined) {
          batchPackedInts[off + 2] = 0
          continue
        }
        let nextCid = classIdByString.get(cls)
        if (nextCid === undefined) {
          nextCid = idToClassName.length + 1
          classIdByString.set(cls, nextCid)
          idToClassName.push(cls)
          pendingNewClasses.push(cls)
        }
        batchPackedInts[off + 2] = nextCid
      }
      const retryClasses = pendingNewClasses.length > 0 ? pendingNewClasses.slice() : null
      let retryOk = false
      try {
        retryOk = batchFn(-1, retryClasses, baseRev, count, batchWrappers, batchPackedInts)
      } catch {
        retryOk = false
      }
      if (retryOk) {
        syncedClassCount = idToClassName.length
        pendingNewClasses.length = 0
        return
      }

      const fallbackClasses = idToClassName.slice()
      resetClassTable()
      dispatchBatchViaDirectFallback(target, count, baseRev, fallbackClasses)
      return
    }

    dispatchBatchViaDirectFallback(target, count, baseRev, idToClassName)
  } finally {
    for (let i = 0; i < count; i += 1) {
      batchWrappers[i] = null
    }
    batchWrappers.length = 0
    batchCount = 0
    isFlushingBatch = false
  }
}

setPendingNodeMetaFlusher(() => flushPendingNodeMeta())

/** Resets internal metadata batching and class dictionary state (for unit tests). */
export function resetNodeMetaBatchStateForTests(): void {
  for (let i = 0; i < batchCount; i += 1) {
    batchWrappers[i] = null
  }
  batchWrappers.length = 0
  batchCount = 0
  batchBaseRevision = 0
  batchRuntime = undefined
  cachedSetNodeMetaBatchFn = undefined
  cachedMetaRuntime = undefined
  cachedSetNodeMetaFn = undefined
  microtaskScheduled = false
  isFlushingBatch = false
  resetClassTable()
}

function enqueueFastNodeMeta(
  runtime: NucRnRuntime,
  tag: number,
  surfaceId: number,
  wrapper: unknown,
  className: string | null,
  inlineFlags: number,
  batchEnabled: boolean,
): void {
  if (batchEnabled) {
    const batchFn = syncBatchRuntime(runtime)
    if (typeof batchFn === 'function') {
      let classId = 0
      let overflowed = false
      if (className !== null && className.length > 0) {
        const existing = classIdByString.get(className)
        if (existing !== undefined) {
          classId = existing
        } else if (idToClassName.length < MAX_CLASS_TABLE) {
          classId = idToClassName.length + 1
          classIdByString.set(className, classId)
          idToClassName.push(className)
          pendingNewClasses.push(className)
        } else {
          overflowed = true
        }
      }
      if (!overflowed) {
        jsRevisionCounter += 1
        if (batchCount === 0) {
          batchBaseRevision = jsRevisionCounter
        }
        ensurePackedCapacity(batchCount + 1)
        const off = batchCount * INTS_PER_BATCH_ITEM
        batchPackedInts[off] = tag
        batchPackedInts[off + 1] = surfaceId
        batchPackedInts[off + 2] = classId
        batchPackedInts[off + 3] = inlineFlags
        batchWrappers[batchCount] = wrapper
        batchCount += 1
        if (batchCount === 1) {
          scheduleBatchMicrotask()
        }
        if (batchCount >= BATCH_FLUSH_THRESHOLD) {
          flushPendingNodeMeta(runtime)
        }
        return
      }
    }
  }

  if (batchCount > 0) {
    flushPendingNodeMeta(runtime)
  }
  jsRevisionCounter += 1
  getCachedSetNodeMeta(runtime)(
    tag,
    surfaceId,
    jsRevisionCounter,
    wrapper,
    className,
    null,
    null,
    inlineFlags,
    null,
  )
}

function patchStyleAttributes(styleAttr: unknown): {
  value: unknown
  changed: boolean
} {
  if (!styleAttr || typeof styleAttr !== 'object') {
    return { value: styleAttr, changed: false }
  }
  const styleMap = styleAttr as Record<string, unknown>
  let allPresent = true
  for (const attr of VALID_NUC_STYLE_ATTRIBUTES) {
    if (styleMap[attr] !== true) {
      allPresent = false
      break
    }
  }
  if (allPresent) return { value: styleAttr, changed: false }

  if (Object.isExtensible(styleMap)) {
    for (const attr of VALID_NUC_STYLE_ATTRIBUTES) {
      styleMap[attr] = true
    }
    return { value: styleMap, changed: false }
  }
  const nextStyleMap: Record<string, unknown> = { ...styleMap }
  for (const attr of VALID_NUC_STYLE_ATTRIBUTES) {
    nextStyleMap[attr] = true
  }
  return { value: nextStyleMap, changed: true }
}

/** Patches a single React Native viewConfig to whitelist `@nucss/rn-lite` attributes without touching `nativeID`. */
export function patchViewConfig(viewConfig: RnViewConfig | undefined): RnViewConfig | undefined {
  if (!viewConfig || typeof viewConfig !== 'object') {
    return viewConfig
  }
  const va = viewConfig.validAttributes
  if (va && typeof va === 'object') {
    const stylePatched = patchStyleAttributes(va.style)

    let allPresent = true
    for (const attr of VALID_NUC_ATTRIBUTES) {
      if (va[attr] !== true) {
        allPresent = false
        break
      }
    }
    if (allPresent) {
      for (const attr of MOTION_EVENT_PROP_KEYS) {
        if (va[attr] !== MOTION_EVENT_ATTR_CONFIG) {
          allPresent = false
          break
        }
      }
    }
    if (allPresent && !stylePatched.changed) return viewConfig

    if (Object.isExtensible(va)) {
      for (const attr of VALID_NUC_ATTRIBUTES) {
        va[attr] = true
      }
      for (const attr of MOTION_EVENT_PROP_KEYS) {
        va[attr] = MOTION_EVENT_ATTR_CONFIG
      }
      if (stylePatched.changed) {
        va.style = stylePatched.value
      }
      return viewConfig
    }
    const nextVa: Record<string, unknown> = { ...va }
    for (const attr of VALID_NUC_ATTRIBUTES) {
      nextVa[attr] = true
    }
    for (const attr of MOTION_EVENT_PROP_KEYS) {
      nextVa[attr] = MOTION_EVENT_ATTR_CONFIG
    }
    if (stylePatched.changed) {
      nextVa.style = stylePatched.value
    }
    return { ...viewConfig, validAttributes: nextVa }
  }

  const nextVa: Record<string, unknown> = {}
  for (const attr of VALID_NUC_ATTRIBUTES) {
    nextVa[attr] = true
  }
  for (const attr of MOTION_EVENT_PROP_KEYS) {
    nextVa[attr] = MOTION_EVENT_ATTR_CONFIG
  }
  return { ...viewConfig, validAttributes: nextVa }
}

function hasAnyMetaKey(payload: Record<string, unknown> | null | undefined): boolean {
  if (!payload || typeof payload !== 'object') return false
  return (
    'className' in payload ||
    NUC_ATTRS_PROP in payload ||
    NUC_VARS_PROP in payload ||
    NUC_INLINE_FLAGS_PROP in payload ||
    NUC_INLINE_KEYS_PROP in payload ||
    NUC_STYLE_CLASS_PROP in payload ||
    NUC_STYLE_VARS_PROP in payload ||
    NUC_STYLE_INLINE_FLAGS_PROP in payload ||
    NUC_STYLE_INLINE_KEYS_PROP in payload
  )
}

/**
 * The `style` properties that native maps to the CSS properties they set (`mapInlineKeyToMask` in
 * `cpp/NucRnRegistry.cpp`, which also maps component props; `test/runtime.test.ts` keeps the lists in step).
 * Component props such as `numberOfLines` or `resizeMode` are left out: React Native's components set them by
 * default, so they say nothing about the author's style.
 */
export const INLINE_STYLE_PROP_KEYS: ReadonlySet<string> = new Set([
  'display', 'position', 'flexDirection', 'flexWrap', 'justifyContent', 'alignItems', 'alignSelf',
  'alignContent', 'flex', 'flexGrow', 'flexShrink', 'flexBasis', 'gap', 'rowGap', 'columnGap', 'width',
  'height', 'minWidth', 'minHeight', 'maxWidth', 'maxHeight', 'aspectRatio', 'padding', 'paddingHorizontal',
  'paddingVertical', 'paddingTop', 'paddingRight', 'paddingBottom', 'paddingLeft', 'paddingStart', 'paddingEnd',
  'paddingInline', 'paddingInlineStart', 'paddingInlineEnd',
  'margin', 'marginHorizontal', 'marginVertical', 'marginTop', 'marginRight', 'marginBottom', 'marginLeft',
  'marginStart', 'marginEnd', 'inset', 'insetHorizontal', 'insetVertical', 'top', 'right', 'bottom', 'left',
  'start', 'end', 'overflow', 'direction', 'zIndex', 'boxSizing', 'borderWidth', 'borderTopWidth',
  'borderRightWidth', 'borderBottomWidth', 'borderLeftWidth', 'borderStartWidth', 'borderEndWidth',
  'backgroundColor', 'borderColor', 'borderTopColor', 'borderRightColor', 'borderBottomColor',
  'borderLeftColor', 'borderStartColor', 'borderEndColor', 'borderStyle', 'borderRadius', 'borderTopLeftRadius',
  'borderTopStartRadius', 'borderTopRightRadius', 'borderTopEndRadius', 'borderBottomRightRadius',
  'borderBottomEndRadius', 'borderBottomLeftRadius', 'borderBottomStartRadius', 'opacity', 'transform',
  'transformOrigin', 'boxShadow', 'filter', 'pointerEvents', 'backfaceVisibility', 'outlineColor',
  'outlineWidth', 'outlineStyle', 'outlineOffset', 'tintColor', 'objectFit', 'visibility', 'mixBlendMode', 'color', 'fontFamily', 'fontSize', 'fontWeight',
  'fontStyle', 'lineHeight', 'letterSpacing', 'textAlign', 'textTransform', 'textDecorationLine',
  'textDecorationColor', 'textDecorationStyle', 'textShadowColor', 'textShadowOffset', 'textShadowRadius',
  'userSelect', 'fontVariant',
])

/** Keys `mapInlineKeyToMask` maps that are component props, not `style` properties. */
export const INLINE_COMPONENT_PROP_KEYS: ReadonlySet<string> = new Set([
  'onTintColor', 'trackColorForTrue', 'resizeMode', 'selectable', 'numberOfLines', 'placeholderTextColor',
  'ellipsizeMode',
])

/**
 * Shared empty key set stored in `derivedKeysByWrapper` for nodes with zero derived inline keys.
 * Never mutated: `derivedInlineStyleKeys` always allocates a fresh `Set` before inserting/deleting.
 */
const EMPTY_KEY_SET: ReadonlySet<string> = new Set()

/**
 * Tracks derived inline style keys per Fabric ShadowNodeWrapper (GC'd automatically when the
 * wrapper is released) so repeated value updates to already-tracked style keys skip redundant
 * JSI calls + native mutex acquisitions.
 */
const derivedKeysByWrapper = new WeakMap<object, ReadonlySet<string>>()

function isSvgRootPayload(payload: Record<string, unknown>): boolean {
  return 'bbWidth' in payload || 'bbHeight' in payload
}

function hasExplicitInlineMeta(payload: Record<string, unknown>): boolean {
  return (
    NUC_INLINE_KEYS_PROP in payload ||
    NUC_INLINE_FLAGS_PROP in payload ||
    NUC_STYLE_INLINE_KEYS_PROP in payload ||
    NUC_STYLE_INLINE_FLAGS_PROP in payload
  )
}

/**
 * Inline style keys of a node that `@nucss/rn-lite`'s JSX runtime did not scan for `style` (an
 * element created by code compiled with another JSX runtime, including one receiving a forwarded
 * `className`), read from its Fabric props: React flattens `style` into them. As in a browser, the
 * element's own style wins over the stylesheet, so preflight's `border-width: 0` or `padding: 0`
 * must not replace a library's inline `borderWidth` or `padding`.
 *
 * Skips `react-native-svg`'s root view (`bbWidth` / `bbHeight`), whose `width`, `height`,
 * `opacity`, `backgroundColor` and `borderWidth` are presentational hints that CSS overrides.
 *
 * On create the keys are the props set; on update they are a change, `~+key,-key`, which native
 * applies to nodes without JSX-authored inline keys. When `prevWrapper` is tracked in
 * `derivedKeysByWrapper`, only actual key additions/removals are emitted.
 */
function derivedInlineStyleKeys(
  payload: Record<string, unknown>,
  isUpdate: boolean,
  shadowNodeWrapper: unknown,
  prevWrapper?: unknown,
): string | null {
  if (isSvgRootPayload(payload)) return null
  const prevKeys =
    isUpdate && prevWrapper != null && typeof prevWrapper === 'object'
      ? derivedKeysByWrapper.get(prevWrapper)
      : undefined
  let nextKeys: Set<string> | undefined
  let out: string | null = null
  for (const key in payload) {
    if (!INLINE_STYLE_PROP_KEYS.has(key)) continue
    const removed = payload[key] === null || payload[key] === undefined
    if (removed && !isUpdate) continue
    if (prevKeys !== undefined) {
      if (removed) {
        if (!prevKeys.has(key)) continue
        ;(nextKeys ??= new Set(prevKeys)).delete(key)
      } else {
        if (prevKeys.has(key)) continue
        ;(nextKeys ??= new Set(prevKeys)).add(key)
      }
    } else if (!isUpdate) {
      ;(nextKeys ??= new Set<string>()).add(key)
    }
    const token = isUpdate ? `${removed ? '-' : '+'}${key}` : key
    out = out === null ? token : `${out},${token}`
  }
  if (shadowNodeWrapper != null && typeof shadowNodeWrapper === 'object') {
    if (!isUpdate) {
      derivedKeysByWrapper.set(shadowNodeWrapper, nextKeys ?? EMPTY_KEY_SET)
    } else if (prevKeys !== undefined) {
      derivedKeysByWrapper.set(shadowNodeWrapper, nextKeys ?? prevKeys)
    }
  }
  if (out === null) return null
  return isUpdate ? `${NUC_INLINE_KEYS_DELTA_PREFIX}${out}` : out
}

function readStringField(
  payload: Record<string, unknown>,
  key: string,
  isUpdate: boolean,
): string | null {
  if (!(key in payload)) return null
  const val = payload[key]
  if (typeof val === 'string') return val
  // On partial updates, explicit null/undefined clears the field (`""`).
  return isUpdate ? '' : null
}

function combineStringFields(
  payload: Record<string, unknown>,
  primaryKey: string,
  styleKey: string,
  separator: string,
  isUpdate: boolean,
): string | null {
  const hasPrimary = primaryKey in payload
  const hasStyle = styleKey in payload
  if (!hasPrimary && !hasStyle) return null

  const primary = hasPrimary ? readStringField(payload, primaryKey, isUpdate) : null
  const styleVal = hasStyle ? readStringField(payload, styleKey, isUpdate) : null

  const a = primary ?? ''
  const b = styleVal ?? ''
  if (a.length > 0 && b.length > 0) {
    return `${a}${separator}${b}`
  }
  if (a.length > 0) return a
  if (b.length > 0) return b
  return isUpdate ? '' : null
}

function readFlagsField(payload: Record<string, unknown>, isUpdate: boolean): number {
  const hasDirect = NUC_INLINE_FLAGS_PROP in payload
  const hasStyle = NUC_STYLE_INLINE_FLAGS_PROP in payload
  if (!hasDirect && !hasStyle) {
    return isUpdate ? -1 : 0
  }
  const directVal = hasDirect ? payload[NUC_INLINE_FLAGS_PROP] : 0
  const styleVal = hasStyle ? payload[NUC_STYLE_INLINE_FLAGS_PROP] : 0
  return (typeof directVal === 'number' ? directVal : 0) | (typeof styleVal === 'number' ? styleVal : 0)
}

function hasMotionPayloadKeys(payload: Record<string, unknown> | null | undefined): boolean {
  if (!payload || typeof payload !== 'object') return false
  for (const key in payload) {
    if (key.charCodeAt(0) === 111 /* 'o' */ && MOTION_EVENT_PROP_SET.has(key)) {
      return true
    }
  }
  return false
}

function extractMotionPatchOnly(payload: Record<string, unknown>): MotionHandlerPatch {
  const patch: MotionHandlerPatch = {}
  for (const key of MOTION_EVENT_PROP_KEYS) {
    if (key in payload) {
      ;(patch as Record<string, unknown>)[key] = payload[key]
    }
  }
  return patch
}

function stripCreatePayload(
  payload: Record<string, unknown>,
  stripNuc: boolean,
  hasMotion: boolean,
): {
  cleanedPayload: Record<string, unknown>
  patch: MotionHandlerPatch | undefined
} {
  const cleanedPayload: Record<string, unknown> = {}
  let patch: MotionHandlerPatch | undefined
  for (const key in payload) {
    if (hasMotion && key.charCodeAt(0) === 111 /* 'o' */ && MOTION_EVENT_PROP_SET.has(key)) {
      ;(patch ??= {} as MotionHandlerPatch)[key as keyof MotionHandlerPatch] = payload[key] as never
    } else if (stripNuc && NUC_PAYLOAD_KEY_SET.has(key)) {
      continue
    } else {
      cleanedPayload[key] = payload[key]
    }
  }
  return { cleanedPayload, patch }
}

function stripMotionPayload(payload: Record<string, unknown>): {
  cleanedPayload: Record<string, unknown>
  cleanedKeyCount: number
  patch: MotionHandlerPatch
} {
  const cleanedPayload: Record<string, unknown> = {}
  let cleanedKeyCount = 0
  const patch: MotionHandlerPatch = {}
  for (const key in payload) {
    if (MOTION_EVENT_PROP_SET.has(key)) {
      ;(patch as Record<string, unknown>)[key] = payload[key]
    } else {
      cleanedPayload[key] = payload[key]
      cleanedKeyCount += 1
    }
  }
  return { cleanedPayload, cleanedKeyCount, patch }
}

function dispatchCreateComplexMeta(
  runtime: NucRnRuntime,
  tag: number,
  surfaceId: number,
  shadowNodeWrapper: unknown,
  payload: Record<string, unknown>,
  noExplicitInline: boolean,
  rawPristineFlags: number,
  hasDerivedStyle: boolean,
  isSvgRoot: boolean,
  batchEnabled: boolean,
): void {
  const className = combineStringFields(payload, 'className', NUC_STYLE_CLASS_PROP, ' ', false)
  const attrsEncoded = readStringField(payload, NUC_ATTRS_PROP, false)
  const inlineVarsEncoded = combineStringFields(
    payload,
    NUC_VARS_PROP,
    NUC_STYLE_VARS_PROP,
    NUC_ENTRY_SEP,
    false,
  )
  let inlineFlags = readFlagsField(payload, false)
  let inlineStyleKeys = combineStringFields(
    payload,
    NUC_INLINE_KEYS_PROP,
    NUC_STYLE_INLINE_KEYS_PROP,
    ',',
    false,
  )
  const pristineFlags =
    (inlineFlags & (NucInlineFlag.HasInlineStyle | NucInlineFlag.ExplicitColor)) !== 0
      ? 0
      : rawPristineFlags
  if (noExplicitInline && pristineFlags === 0 && !isSvgRoot) {
    if (hasDerivedStyle) {
      const derivedKeys = derivedInlineStyleKeys(payload, false, shadowNodeWrapper)
      if (derivedKeys !== null) {
        inlineStyleKeys = derivedKeys
        inlineFlags |= NucInlineFlag.HasInlineStyle | NucInlineFlag.DerivedInlineKeys
      }
    } else if (shadowNodeWrapper != null && typeof shadowNodeWrapper === 'object') {
      derivedKeysByWrapper.set(shadowNodeWrapper, EMPTY_KEY_SET)
    }
  }
  inlineFlags |= pristineFlags

  if (
    batchEnabled &&
    attrsEncoded === null &&
    inlineVarsEncoded === null &&
    inlineStyleKeys === null &&
    inlineFlags >= 0
  ) {
    enqueueFastNodeMeta(runtime, tag, surfaceId, shadowNodeWrapper, className, inlineFlags, true)
    return
  }

  if (batchCount > 0) {
    flushPendingNodeMeta(runtime)
  }
  jsRevisionCounter += 1
  getCachedSetNodeMeta(runtime)(
    tag,
    surfaceId,
    jsRevisionCounter,
    shadowNodeWrapper,
    className,
    attrsEncoded,
    inlineVarsEncoded,
    inlineFlags,
    inlineStyleKeys,
  )
}

function dispatchUpdateNodeMeta(
  runtime: NucRnRuntime | undefined,
  shadowNodeWrapper: unknown,
  payload: Record<string, unknown> | null | undefined,
  prevWrapper: unknown,
): void {
  if (!runtime || !payload) return
  if (!hasAnyMetaKey(payload)) {
    const derivedKeys = derivedInlineStyleKeys(payload, true, shadowNodeWrapper, prevWrapper)
    if (derivedKeys === null) return
    if (batchCount > 0) {
      flushPendingNodeMeta(runtime)
    }
    jsRevisionCounter += 1
    getCachedSetNodeMeta(runtime)(
      0,
      0,
      jsRevisionCounter,
      shadowNodeWrapper,
      null,
      null,
      null,
      -1,
      derivedKeys,
    )
    return
  }
  const className = combineStringFields(payload, 'className', NUC_STYLE_CLASS_PROP, ' ', true)
  const attrsEncoded = readStringField(payload, NUC_ATTRS_PROP, true)
  const inlineVarsEncoded = combineStringFields(
    payload,
    NUC_VARS_PROP,
    NUC_STYLE_VARS_PROP,
    NUC_ENTRY_SEP,
    true,
  )
  const inlineFlags = readFlagsField(payload, true)
  let inlineStyleKeys = combineStringFields(
    payload,
    NUC_INLINE_KEYS_PROP,
    NUC_STYLE_INLINE_KEYS_PROP,
    ',',
    true,
  )
  if (!hasExplicitInlineMeta(payload)) {
    const derivedKeys = derivedInlineStyleKeys(payload, true, shadowNodeWrapper, prevWrapper)
    if (derivedKeys !== null) {
      inlineStyleKeys = derivedKeys
    }
  }

  if (batchCount > 0) {
    flushPendingNodeMeta(runtime)
  }
  jsRevisionCounter += 1
  getCachedSetNodeMeta(runtime)(
    0,
    0,
    jsRevisionCounter,
    shadowNodeWrapper,
    className,
    attrsEncoded,
    inlineVarsEncoded,
    inlineFlags,
    inlineStyleKeys,
  )
}

function obtainPrivateInterface(options?: InstallRuntimeOptions): RnPrivateInterface {
  if (options?.privateInterface !== undefined) {
    return options.privateInterface
  }
  if (options?.loader === undefined) {
    // Under Metro, `withNucss()` redirects `./privateInterfaceTarget.ts` directly to RN's private
    // interface module, so `privateInterfaceTarget` itself (or `.default`) IS the interface.
    const mod = privateInterfaceTarget as unknown as Record<string, unknown>
    if ('ReactNativeViewConfigRegistry' in mod || 'fabricUIManager' in mod) {
      return mod as RnPrivateInterface
    }
    const def = mod.default
    if (
      def != null &&
      typeof def === 'object' &&
      ('ReactNativeViewConfigRegistry' in (def as Record<string, unknown>) ||
        'fabricUIManager' in (def as Record<string, unknown>))
    ) {
      return def as RnPrivateInterface
    }
  }
  return resolveRnPrivateInterface(options?.loader)
}

/**
 * Installs B1 hooks on React Native's private interface (`ReactNativeViewConfigRegistry` +
 * `fabricUIManager`). Safe to call repeatedly (idempotent across Fast Refresh, including
 * frozen ESM namespace wrappers and sealed objects).
 */
export function installRnRuntime(options?: InstallRuntimeOptions): boolean {
  const rpi = obtainPrivateInterface(options)
  const g = globalThis as { nativeFabricUIManager?: RnFabricUIManager }
  const rpiFabric = rpi.fabricUIManager
  const usingGlobalFabric = !rpiFabric
  const fabric = rpiFabric ?? g.nativeFabricUIManager
  if (!fabric) {
    return false
  }

  const registry = rpi.ReactNativeViewConfigRegistry
  const fabricPatched = isPatchedObject(fabric)
  const registryPatched = !registry || isPatchedObject(registry)
  if (fabricPatched && registryPatched) {
    markPatchedObject(rpi)
    return true
  }

  const getRuntime = (): NucRnRuntime | undefined => options?.runtime ?? tryGetNativeRuntimeRaw()
  const stripNucOnCreate = options?.stripNucPropsOnCreate ?? DEFAULT_STRIP_NUC_PROPS_ON_CREATE

  // 1. Whitelist `className` and internal `@nucss/rn-lite` attributes in ViewConfigRegistry
  // without mutating `nativeID`. Cache patched configs per name with invalidation on `register`.
  if (registry && !registryPatched) {
    const patchedConfigsByName = new Map<string, RnViewConfig>()
    if (typeof registry.get === 'function') {
      const origGet = registry.get
      replaceMethod(registry, 'get', function wrappedGet(this: unknown, name: string) {
        const cached = patchedConfigsByName.get(name)
        if (cached !== undefined) return cached
        const patched = patchViewConfig(origGet.call(this, name))
        if (patched !== undefined) {
          patchedConfigsByName.set(name, patched)
        }
        return patched
      })
    }
    if (typeof registry.register === 'function') {
      const origRegister = registry.register
      replaceMethod(
        registry,
        'register',
        function wrappedRegister(this: unknown, name: string, cb: () => RnViewConfig) {
          patchedConfigsByName.delete(name)
          return origRegister.call(this, name, () => {
            const patched = patchViewConfig(cb()) as RnViewConfig
            if (patched !== undefined) {
              patchedConfigsByName.set(name, patched)
            }
            return patched
          })
        },
      )
    }
    markPatchedObject(registry)
  }

  // 2. Wrap Fabric node creation and prop cloning.
  // - On RN 0.87+: patches `rpi.fabricUIManager` ONLY (never touches `global.nativeFabricUIManager`).
  // - On RN 0.82–0.86 (where `ReactNativePrivateInterface` does not expose `fabricUIManager` and
  //   `ReactFabric` destructures `global.nativeFabricUIManager` at module init): wraps the global
  //   binding in a self-restoring Proxy that restores the untouched C++ `UIManagerBinding`
  //   HostObject as soon as `ReactFabric` finishes module initialization (`registerEventHandler`),
  //   preserving `UIManagerBinding::getBinding(runtime)` for all native libraries.
  // Each hook invokes the original Fabric call FIRST so `setNodeMeta` receives the exact
  // `ShadowNodeWrapper` created for this revision (Concurrent Rendering safety).
  if (!fabricPatched) {
    let restoreGlobalFabric: (() => void) | undefined
    const hasCompleteRoot = typeof fabric.completeRoot === 'function'

    // A class, ancestor or later stylesheet can enable user-select on an initially
    // plain paragraph. Fabric cannot switch its manager when cloning the same family.
    // Pick the selection-capable host at creation without setting the selectable prop.
    let textRuntime: NucRnRuntime | undefined
    let textHost = 'RCTText'
    function paragraphHost(runtime: NucRnRuntime | undefined): string {
      if (runtime !== textRuntime) {
        textRuntime = runtime
        const android = runtime as (NucRnRuntime & { __useSelectableText?: boolean }) | undefined
        textHost = android?.__useSelectableText === true ? 'RCTSelectableText' : 'RCTText'
      }
      return textHost
    }

    // Optional, private Android capability. Resolve the HostObject property once
    // per binding. Never keep a JS wrapper or payload alive after this call.
    type Capture = (next: unknown, prev?: unknown, keys?: Record<string, unknown> | null) => void
    let captureRuntime: NucRnRuntime | undefined
    let capture: Capture | undefined
    function mountCapture(runtime: NucRnRuntime | undefined): Capture | undefined {
      if (runtime !== captureRuntime) {
        captureRuntime = runtime
        const fn = (runtime as (NucRnRuntime & { __captureMount?: Capture }) | undefined)?.__captureMount
        capture = typeof fn === 'function' ? fn : undefined
      }
      return capture
    }
    function captureCreate(runtime: NucRnRuntime | undefined, name: string, wrapper: unknown) {
      // JS aliases vary by RN version. Native checks the actual FormsView,
      // descriptor and family before allocating a snapshot or reading keys.
      if (name === 'RCTRawText' || name === 'RawText' || name === 'RCTVirtualText' ||
          name === 'VirtualText' || name === 'Text') return
      mountCapture(runtime)?.(wrapper)
    }

    const makeWrappedCreateNode = (
      origCreateNode: NonNullable<RnFabricUIManager['createNode']>,
      fixedThis?: unknown,
    ) =>
      function wrappedCreateNode(
        this: unknown,
        tag: number,
        viewName: string,
        surfaceId: number,
        propsPayload: Record<string, unknown> | null,
        internalInstanceHandle: unknown,
      ) {
        if (restoreGlobalFabric !== undefined) restoreGlobalFabric()
        if (viewName === 'RCTText') viewName = paragraphHost(getRuntime())
        // RawText leaves carry only `{ text }` and are skipped unconditionally by native commit hooks.
        if (viewName === 'RCTRawText' || propsPayload == null) {
          const wrapper = origCreateNode.call(
            fixedThis ?? this,
            tag,
            viewName,
            surfaceId,
            propsPayload,
            internalInstanceHandle,
          )
          if (viewName !== 'RCTRawText') captureCreate(getRuntime(), viewName, wrapper)
          return wrapper
        }

        // Single-pass payload classification: motion keys, nucss metadata, pristine host/text signature,
        // SVG root hints, and derived inline style presence without intermediate allocations.
        let hasClassName = false
        let hasOtherNucMeta = false
        let hasExplicitInline = false
        let hasMotion = false
        let hasNonNucKey = false
        let isSvgRoot = false
        let hasDerivedStyle = false
        let pristineValid = true
        let textSig = 0

        for (const key in propsPayload) {
          const c0 = key.charCodeAt(0)
          if (c0 === 99 /* 'c' */ && key === 'className') {
            hasClassName = true
            continue
          }
          if (c0 === 95 /* '_' */ && key.charCodeAt(1) === 95 /* '_' */) {
            if (
              key === NUC_INLINE_FLAGS_PROP ||
              key === NUC_INLINE_KEYS_PROP ||
              key === NUC_STYLE_INLINE_FLAGS_PROP ||
              key === NUC_STYLE_INLINE_KEYS_PROP
            ) {
              hasExplicitInline = true
              hasOtherNucMeta = true
              continue
            }
            if (
              key === NUC_ATTRS_PROP ||
              key === NUC_VARS_PROP ||
              key === NUC_STYLE_CLASS_PROP ||
              key === NUC_STYLE_VARS_PROP
            ) {
              hasOtherNucMeta = true
              continue
            }
          }
          if (c0 === 111 /* 'o' */ && MOTION_EVENT_PROP_SET.has(key)) {
            hasMotion = true
            continue
          }
          if (c0 === 98 /* 'b' */ && (key === 'bbWidth' || key === 'bbHeight')) {
            isSvgRoot = true
          }
          const val = propsPayload[key]
          if (val === undefined) {
            continue
          }
          hasNonNucKey = true
          if (pristineValid) {
            if (c0 === 97 /* 'a' */) {
              if (key === 'accessible') {
                if (val === true) textSig |= 1 << 0
                else if (val === false) textSig |= 1 << 1
                else pristineValid = false
              } else if (key === 'allowFontScaling' && val === true) {
                textSig |= 1 << 2
              } else {
                pristineValid = false
              }
            } else if (c0 === 100 /* 'd' */ && key === 'disabled' && val === false) {
              textSig |= 1 << 3
            } else if (c0 === 101 /* 'e' */ && key === 'ellipsizeMode' && val === 'tail') {
              textSig |= 1 << 4
            } else if (c0 === 111 /* 'o' */ && key === 'overflow' && val === 'hidden') {
              textSig |= 1 << 5
            } else {
              pristineValid = false
            }
          }
          if (!hasDerivedStyle && val !== null && INLINE_STYLE_PROP_KEYS.has(key)) {
            hasDerivedStyle = true
          }
        }

        const hasNucKey = hasClassName || hasOtherNucMeta
        let forwardPayload: Record<string, unknown> | null = propsPayload
        let motionPatch: MotionHandlerPatch | undefined
        if (stripNucOnCreate && (hasNucKey || hasMotion)) {
          if (!hasNonNucKey) {
            forwardPayload = null
            if (hasMotion) {
              motionPatch = extractMotionPatchOnly(propsPayload)
            }
          } else {
            const stripped = stripCreatePayload(propsPayload, true, hasMotion)
            forwardPayload = stripped.cleanedPayload
            motionPatch = stripped.patch
          }
        } else if (hasMotion) {
          const stripped = stripMotionPayload(propsPayload)
          forwardPayload = stripped.cleanedPayload
          motionPatch = stripped.patch
        }

        const wrapper = origCreateNode.call(
          fixedThis ?? this,
          tag,
          viewName,
          surfaceId,
          forwardPayload,
          internalInstanceHandle,
        )
        const runtime = getRuntime()
        captureCreate(runtime, viewName, wrapper)
        if (runtime !== undefined) {
          const pristineFlags = !pristineValid
            ? 0
            : textSig === 0
              ? NucInlineFlag.PristinePureHostProps
              : NucInlineFlag.PristineDefaultTextProps | (textSig << NucInlineFlag.PristineTextSigShift)
          if (hasClassName && !hasOtherNucMeta) {
            const rawCls = propsPayload.className
            const className = typeof rawCls === 'string' && rawCls.length > 0 ? rawCls : null
            let derivedKeys: string | null = null
            if (pristineFlags === 0 && !isSvgRoot) {
              if (hasDerivedStyle) {
                derivedKeys = derivedInlineStyleKeys(propsPayload, false, wrapper)
              } else if (wrapper != null && typeof wrapper === 'object') {
                derivedKeysByWrapper.set(wrapper, EMPTY_KEY_SET)
              }
            }
            const inlineFlags =
              derivedKeys !== null
                ? NucInlineFlag.HasInlineStyle | NucInlineFlag.DerivedInlineKeys
                : pristineFlags
            if (derivedKeys === null) {
              enqueueFastNodeMeta(
                runtime,
                tag,
                surfaceId,
                wrapper,
                className,
                inlineFlags,
                hasCompleteRoot,
              )
            } else {
              if (batchCount > 0) {
                flushPendingNodeMeta(runtime)
              }
              jsRevisionCounter += 1
              getCachedSetNodeMeta(runtime)(
                tag,
                surfaceId,
                jsRevisionCounter,
                wrapper,
                className,
                null,
                null,
                inlineFlags,
                derivedKeys,
              )
            }
          } else if (!hasClassName && !hasOtherNucMeta) {
            if (pristineFlags !== 0 || !hasDerivedStyle || isSvgRoot) {
              if (!isSvgRoot && wrapper != null && typeof wrapper === 'object') {
                derivedKeysByWrapper.set(wrapper, EMPTY_KEY_SET)
              }
            } else {
              const derivedKeys = derivedInlineStyleKeys(propsPayload, false, wrapper)
              if (derivedKeys !== null) {
                if (batchCount > 0) {
                  flushPendingNodeMeta(runtime)
                }
                jsRevisionCounter += 1
                getCachedSetNodeMeta(runtime)(
                  tag,
                  surfaceId,
                  jsRevisionCounter,
                  wrapper,
                  null,
                  null,
                  null,
                  NucInlineFlag.HasInlineStyle | NucInlineFlag.DerivedInlineKeys,
                  derivedKeys,
                )
              }
            }
          } else {
            dispatchCreateComplexMeta(
              runtime,
              tag,
              surfaceId,
              wrapper,
              propsPayload,
              !hasExplicitInline,
              pristineFlags,
              hasDerivedStyle,
              isSvgRoot,
              hasCompleteRoot,
            )
          }
        }
        if (motionPatch !== undefined) {
          if (batchCount > 0) {
            flushPendingNodeMeta(runtime)
          }
          bindNodeMotionEvents(runtime, tag, surfaceId, wrapper, motionPatch, false)
        }
        return wrapper
      }

    const makeWrappedCompleteRoot = (
      origCompleteRoot: NonNullable<RnFabricUIManager['completeRoot']>,
      fixedThis?: unknown,
    ) =>
      function wrappedCompleteRoot(this: unknown, ...args: unknown[]) {
        if (restoreGlobalFabric !== undefined) restoreGlobalFabric()
        try {
          flushPendingNodeMeta(getRuntime())
        } catch {
          // Never allow a metadata flush failure to prevent Fabric from completing the commit.
        }
        return (origCompleteRoot as (...a: unknown[]) => unknown).apply(fixedThis ?? this, args)
      }

    const makeWrappedCloneNodeWithNewProps = (
      origCloneProps: NonNullable<RnFabricUIManager['cloneNodeWithNewProps']>,
      fixedThis?: unknown,
    ) =>
      function wrappedCloneNodeWithNewProps(
        this: unknown,
        shadowNodeWrapper: unknown,
        updatePayload: Record<string, unknown> | null,
      ) {
        if (restoreGlobalFabric !== undefined) restoreGlobalFabric()
        const motion = hasMotionPayloadKeys(updatePayload)
          ? stripMotionPayload(updatePayload!)
          : undefined
        const runtime = getRuntime()
        if (motion !== undefined && motion.cleanedKeyCount === 0) {
          // Only motion event handler references changed: update JS/native bindings without
          // allocating a redundant Fabric ShadowNode clone.
          if (batchCount > 0) {
            flushPendingNodeMeta(runtime)
          }
          bindNodeMotionEvents(runtime, 0, 0, shadowNodeWrapper, motion.patch, true)
          return shadowNodeWrapper
        }
        const forwardPayload = motion !== undefined ? motion.cleanedPayload : updatePayload
        const nextWrapper = origCloneProps.call(
          fixedThis ?? this,
          shadowNodeWrapper,
          forwardPayload,
        )
        if (forwardPayload != null) mountCapture(runtime)?.(nextWrapper, shadowNodeWrapper, forwardPayload)
        dispatchUpdateNodeMeta(runtime, nextWrapper, forwardPayload, shadowNodeWrapper)
        if (motion !== undefined) {
          if (batchCount > 0) {
            flushPendingNodeMeta(runtime)
          }
          bindNodeMotionEvents(runtime, 0, 0, nextWrapper, motion.patch, true)
        }
        return nextWrapper
      }

    const makeWrappedCloneNodeWithNewChildrenAndProps = (
      origCloneChildrenProps: NonNullable<RnFabricUIManager['cloneNodeWithNewChildrenAndProps']>,
      fixedThis?: unknown,
    ) =>
      function wrappedCloneNodeWithNewChildrenAndProps(this: unknown, ...args: unknown[]) {
        if (restoreGlobalFabric !== undefined) restoreGlobalFabric()
        const payloadIndex = args.length >= 3 ? 2 : 1
        const updatePayload = args[payloadIndex] as Record<string, unknown> | null
        const motion = hasMotionPayloadKeys(updatePayload)
          ? stripMotionPayload(updatePayload!)
          : undefined
        let nextArgs = args
        const forwardPayload = motion !== undefined ? motion.cleanedPayload : updatePayload
        if (motion !== undefined) {
          nextArgs = args.slice()
          nextArgs[payloadIndex] = forwardPayload
        }
        const nextWrapper = origCloneChildrenProps.apply(fixedThis ?? this, nextArgs)
        const runtime = getRuntime()
        // Unlike the props-only fast return, Fabric cloned the children and
        // received a props object even when stripping handlers left it empty.
        if (forwardPayload != null) {
          mountCapture(runtime)?.(nextWrapper, args[0], forwardPayload)
        }
        dispatchUpdateNodeMeta(runtime, nextWrapper, forwardPayload, args[0])
        if (motion !== undefined) {
          if (batchCount > 0) {
            flushPendingNodeMeta(runtime)
          }
          bindNodeMotionEvents(runtime, 0, 0, nextWrapper, motion.patch, true)
        }
        return nextWrapper
      }

    if (usingGlobalFabric) {
      const origCreateNode = typeof fabric.createNode === 'function' ? fabric.createNode : undefined
      const origCloneProps =
        typeof fabric.cloneNodeWithNewProps === 'function'
          ? fabric.cloneNodeWithNewProps
          : undefined
      const origCloneChildrenProps =
        typeof fabric.cloneNodeWithNewChildrenAndProps === 'function'
          ? fabric.cloneNodeWithNewChildrenAndProps
          : undefined
      const origCompleteRoot =
        typeof fabric.completeRoot === 'function' ? fabric.completeRoot : undefined
      const origRegisterEventHandler =
        typeof (fabric as Record<string, unknown>).registerEventHandler === 'function'
          ? ((fabric as Record<string, unknown>).registerEventHandler as (
              ...args: unknown[]
            ) => unknown)
          : undefined

      const wrappedCreate = origCreateNode
        ? makeWrappedCreateNode(origCreateNode, fabric)
        : undefined
      const wrappedCloneProps = origCloneProps
        ? makeWrappedCloneNodeWithNewProps(origCloneProps, fabric)
        : undefined
      const wrappedCloneChildrenProps = origCloneChildrenProps
        ? makeWrappedCloneNodeWithNewChildrenAndProps(origCloneChildrenProps, fabric)
        : undefined
      const wrappedCompleteRoot = origCompleteRoot
        ? makeWrappedCompleteRoot(origCompleteRoot, fabric)
        : undefined

      let fabricProxy: RnFabricUIManager | undefined
      restoreGlobalFabric = () => {
        if (fabricProxy && g.nativeFabricUIManager === fabricProxy) {
          g.nativeFabricUIManager = fabric
          restoreGlobalFabric = undefined
        }
      }

      const wrappedRegisterEventHandler = origRegisterEventHandler
        ? function wrappedRegisterEventHandler(...args: unknown[]) {
            if (restoreGlobalFabric !== undefined) restoreGlobalFabric()
            return origRegisterEventHandler.apply(fabric, args)
          }
        : undefined

      fabricProxy = new Proxy(fabric, {
        get(target, prop) {
          if (prop === B1_INSTALLED_SYMBOL) return true
          if (prop === 'createNode' && wrappedCreate) return wrappedCreate
          if (prop === 'cloneNodeWithNewProps' && wrappedCloneProps) return wrappedCloneProps
          if (prop === 'cloneNodeWithNewChildrenAndProps' && wrappedCloneChildrenProps) {
            return wrappedCloneChildrenProps
          }
          if (prop === 'completeRoot' && wrappedCompleteRoot) return wrappedCompleteRoot
          if (prop === 'registerEventHandler' && wrappedRegisterEventHandler) {
            return wrappedRegisterEventHandler
          }
          const value = Reflect.get(target, prop, target)
          return typeof value === 'function' ? value.bind(target) : value
        },
      })

      getPatchedObjects().add(fabric)
      getPatchedObjects().add(fabricProxy)
      g.nativeFabricUIManager = fabricProxy
    } else {
      if (typeof fabric.createNode === 'function') {
        replaceMethod(fabric, 'createNode', makeWrappedCreateNode(fabric.createNode))
      }
      if (typeof fabric.cloneNodeWithNewProps === 'function') {
        replaceMethod(
          fabric,
          'cloneNodeWithNewProps',
          makeWrappedCloneNodeWithNewProps(fabric.cloneNodeWithNewProps),
        )
      }
      if (typeof fabric.cloneNodeWithNewChildrenAndProps === 'function') {
        replaceMethod(
          fabric,
          'cloneNodeWithNewChildrenAndProps',
          makeWrappedCloneNodeWithNewChildrenAndProps(fabric.cloneNodeWithNewChildrenAndProps),
        )
      }
      if (typeof fabric.completeRoot === 'function') {
        replaceMethod(fabric, 'completeRoot', makeWrappedCompleteRoot(fabric.completeRoot))
      }
      markPatchedObject(fabric)
    }
  }

  markPatchedObject(rpi)
  return true
}

/** Alias retained for `@nucss/rn-lite` compatibility. */
export const installRnLiteRuntime = installRnRuntime
