// CSS transition & @keyframes motion event registry and view-recycling `resetMotion()` API
// for `@nucss/rn-lite`.
//
// Zero C++ references to JS functions: native delivers event batches via `CallInvoker::invokeAsync`
// to a non-enumerable `globalThis.__nucRnMotionEventsCallback(batch)`, and sends unmount cleanup
// events (`kind === 0`) so unmounted node/surface handlers never leak.
//
// Zero top-level imports of `react-native` (preserves B2 Node.js import safety).
import { getNucssPackageName, tryGetNativeRuntime, type NucRnRuntime } from './nativeRuntime.ts'
import { resolveFabricTarget, type CSSVariableRef } from './values.ts'

/** Event payload delivered to `onTransitionRun`, `onTransitionStart`, `onTransitionEnd`, `onTransitionCancel`. */
export interface TransitionEvent {
  readonly propertyName: string
  readonly elapsedTime: number
}

/** Event payload delivered to `onAnimationStart`, `onAnimationIteration`, `onAnimationEnd`, `onAnimationCancel`. */
export interface AnimationEvent {
  readonly animationName: string
  readonly elapsedTime: number
}

/** Optional CSS motion event handler props accepted on styled RN components. */
export interface NucMotionEventProps {
  onTransitionRun?: (event: TransitionEvent) => void
  onTransitionStart?: (event: TransitionEvent) => void
  onTransitionEnd?: (event: TransitionEvent) => void
  onTransitionCancel?: (event: TransitionEvent) => void
  onAnimationStart?: (event: AnimationEvent) => void
  onAnimationIteration?: (event: AnimationEvent) => void
  onAnimationEnd?: (event: AnimationEvent) => void
  onAnimationCancel?: (event: AnimationEvent) => void
}

/** Motion event bitmask values synchronized with `NucRnMotionEventKind` in `nucss_rn.h`. */
export const NucMotionEventKind = {
  None: 0,
  TransitionRun: 1 << 0,
  TransitionStart: 1 << 1,
  TransitionEnd: 1 << 2,
  TransitionCancel: 1 << 3,
  AnimationStart: 1 << 4,
  AnimationIteration: 1 << 5,
  AnimationEnd: 1 << 6,
  AnimationCancel: 1 << 7,
} as const

export type MotionEventPropKey = keyof NucMotionEventProps

/** All 8 CSS transition / animation event prop names handled by Fabric runtime hooks. */
export const MOTION_EVENT_PROP_KEYS: readonly MotionEventPropKey[] = [
  'onTransitionRun',
  'onTransitionStart',
  'onTransitionEnd',
  'onTransitionCancel',
  'onAnimationStart',
  'onAnimationIteration',
  'onAnimationEnd',
  'onAnimationCancel',
] as const

export type MotionHandlerBag = Partial<NucMotionEventProps>

export type MotionHandlerPatch = Partial<Record<MotionEventPropKey, unknown>>

/** Computes the 8-bit `NucMotionEventKind` mask for a handler bag. */
export function computeMotionEventMask(handlers: MotionHandlerBag | null | undefined): number {
  if (!handlers || typeof handlers !== 'object') return 0
  let mask = 0
  if (typeof handlers.onTransitionRun === 'function') mask |= NucMotionEventKind.TransitionRun
  if (typeof handlers.onTransitionStart === 'function') mask |= NucMotionEventKind.TransitionStart
  if (typeof handlers.onTransitionEnd === 'function') mask |= NucMotionEventKind.TransitionEnd
  if (typeof handlers.onTransitionCancel === 'function') mask |= NucMotionEventKind.TransitionCancel
  if (typeof handlers.onAnimationStart === 'function') mask |= NucMotionEventKind.AnimationStart
  if (typeof handlers.onAnimationIteration === 'function') {
    mask |= NucMotionEventKind.AnimationIteration
  }
  if (typeof handlers.onAnimationEnd === 'function') mask |= NucMotionEventKind.AnimationEnd
  if (typeof handlers.onAnimationCancel === 'function') mask |= NucMotionEventKind.AnimationCancel
  return mask
}

export interface NativeMotionEventRecord {
  readonly surfaceId: number
  readonly tag: number
  readonly kind: number
  readonly name?: string
  readonly elapsedTime: number
}

export interface ResetMotionOptions {
  /** Also cancel and snap active transitions/animations on all descendants (recommended for FlashList cells). */
  readonly subtree?: boolean
}

const MOTION_EVENTS_CALLBACK_KEY = '__nucRnMotionEventsCallback'

const handlersBySurface = new Map<number, Map<number, MotionHandlerBag>>()
let totalListeners = 0
let nativeListenerActive = false
let boundRuntime: NucRnRuntime | undefined

function dispatchBatch(batch: readonly NativeMotionEventRecord[]): void {
  if (!Array.isArray(batch) || batch.length === 0) return

  let removedAny = false
  for (let i = 0; i < batch.length; i++) {
    const ev = batch[i]
    if (!ev) continue
    const surfaceMap = handlersBySurface.get(ev.surfaceId)
    if (ev.kind === NucMotionEventKind.None) {
      if (surfaceMap !== undefined) {
        if (ev.tag === 0) {
          totalListeners = Math.max(0, totalListeners - surfaceMap.size)
          handlersBySurface.delete(ev.surfaceId)
          removedAny = true
        } else if (surfaceMap.delete(ev.tag)) {
          totalListeners = Math.max(0, totalListeners - 1)
          if (surfaceMap.size === 0) {
            handlersBySurface.delete(ev.surfaceId)
          }
          removedAny = true
        }
      }
      continue
    }

    const bag = surfaceMap?.get(ev.tag)
    if (bag === undefined) continue

    const name = ev.name ?? ''
    const elapsedTime = ev.elapsedTime
    try {
      switch (ev.kind) {
        case NucMotionEventKind.TransitionRun:
          bag.onTransitionRun?.({ propertyName: name, elapsedTime })
          break
        case NucMotionEventKind.TransitionStart:
          bag.onTransitionStart?.({ propertyName: name, elapsedTime })
          break
        case NucMotionEventKind.TransitionEnd:
          bag.onTransitionEnd?.({ propertyName: name, elapsedTime })
          break
        case NucMotionEventKind.TransitionCancel:
          bag.onTransitionCancel?.({ propertyName: name, elapsedTime })
          break
        case NucMotionEventKind.AnimationStart:
          bag.onAnimationStart?.({ animationName: name, elapsedTime })
          break
        case NucMotionEventKind.AnimationIteration:
          bag.onAnimationIteration?.({ animationName: name, elapsedTime })
          break
        case NucMotionEventKind.AnimationEnd:
          bag.onAnimationEnd?.({ animationName: name, elapsedTime })
          break
        case NucMotionEventKind.AnimationCancel:
          bag.onAnimationCancel?.({ animationName: name, elapsedTime })
          break
      }
    } catch (err) {
      const reportFn = (globalThis as { reportError?: (error: unknown) => void }).reportError
      if (typeof reportFn === 'function') {
        reportFn(err)
      } else if (typeof console !== 'undefined' && typeof console.error === 'function') {
        console.error(`[${getNucssPackageName()}] motion event handler error:`, err)
      }
    }
  }

  if (removedAny && totalListeners === 0) {
    syncMotionListenerState(tryGetNativeRuntime())
  }
}

function installGlobalMotionCallback(): void {
  const g = globalThis as Record<string, unknown>
  if (g[MOTION_EVENTS_CALLBACK_KEY] === dispatchBatch) return
  Object.defineProperty(globalThis, MOTION_EVENTS_CALLBACK_KEY, {
    value: dispatchBatch,
    writable: true,
    configurable: true,
    enumerable: false,
  })
}

function syncMotionListenerState(runtime: NucRnRuntime | undefined): void {
  if (totalListeners > 0) {
    installGlobalMotionCallback()
    if (runtime !== undefined && (!nativeListenerActive || boundRuntime !== runtime)) {
      runtime.setMotionEventsListenerActive?.(true)
      nativeListenerActive = true
      boundRuntime = runtime
    }
  } else if (nativeListenerActive) {
    ;(runtime ?? boundRuntime)?.setMotionEventsListenerActive?.(false)
    nativeListenerActive = false
    boundRuntime = undefined
  }
}

/**
 * Binds, patches, or removes motion event handlers for a Fabric node right after
 * `createNode` / `cloneNode*`. Native `NucRnRegistry` stores a `weak_ptr<const ShadowNode>`
 * alongside each uncommitted `motionEventMasks` entry and emits `kind === 0` cleanup records
 * when discarded concurrent renders (Suspense / `startTransition`) expire, preventing leaks.
 */
export function bindNodeMotionEvents(
  runtime: NucRnRuntime | undefined,
  tag: number,
  surfaceId: number,
  shadowNodeWrapper: unknown,
  patch: MotionHandlerPatch,
  isUpdate: boolean,
): void {
  let keySurface = surfaceId
  let keyTag = tag

  if (keyTag <= 0) {
    // Resolve authoritative `(surfaceId, tag)` from `shadowNodeWrapper` without mutating mask yet.
    const resolved = runtime?.setNodeMotionEvents?.(0, 0, shadowNodeWrapper, -1)
    if (!resolved || resolved.tag <= 0) return
    keySurface = resolved.surfaceId
    keyTag = resolved.tag
  }

  let surfaceMap = handlersBySurface.get(keySurface)
  const prevBag = isUpdate ? surfaceMap?.get(keyTag) : undefined
  const nextBag: MotionHandlerBag = prevBag ? { ...prevBag } : {}

  for (const key of MOTION_EVENT_PROP_KEYS) {
    if (!(key in patch)) continue
    const fn = patch[key]
    if (typeof fn === 'function') {
      ;(nextBag as Record<string, unknown>)[key] = fn
    } else {
      delete nextBag[key]
    }
  }

  const mask = computeMotionEventMask(nextBag)
  runtime?.setNodeMotionEvents?.(keyTag, keySurface, shadowNodeWrapper, mask)

  if (mask === 0) {
    if (surfaceMap?.delete(keyTag)) {
      totalListeners = Math.max(0, totalListeners - 1)
      if (surfaceMap.size === 0) {
        handlersBySurface.delete(keySurface)
      }
      syncMotionListenerState(runtime)
    }
    return
  }

  if (surfaceMap === undefined) {
    surfaceMap = new Map<number, MotionHandlerBag>()
    handlersBySurface.set(keySurface, surfaceMap)
  }
  const existed = surfaceMap.has(keyTag)
  surfaceMap.set(keyTag, nextBag)
  if (!existed) {
    totalListeners += 1
  }
  syncMotionListenerState(runtime)
}

/**
 * Cancels active CSS transitions and `@keyframes` animations on `target` (and optionally its
 * entire subtree when `{ subtree: true }` is passed) and marks the node to snap on its next
 * style update within a 500ms recycling window — designed for recycled list cells (e.g. FlashList).
 * If updated props arrive later than 500ms after the reset, normal transitions resume automatically.
 *
 * Returns `true` if a live native node was reset, or `false` when unmounted / no native runtime.
 */
export function resetMotion(target: CSSVariableRef, options?: ResetMotionOptions): boolean {
  const runtime = tryGetNativeRuntime()
  if (runtime?.resetMotion === undefined) return false

  const resolved = resolveFabricTarget(target)
  const subtree = options?.subtree === true
  switch (resolved.kind) {
    case 'unmounted':
      return false
    case 'wrapper':
      return runtime.resetMotion(resolved.wrapper, subtree)
    case 'surfaceTag':
      return runtime.resetMotion(resolved.tag, resolved.surfaceId, subtree)
    case 'tag':
      return runtime.resetMotion(resolved.tag, subtree)
  }
}

/** Diagnostics helper for tests: returns current count of registered motion event nodes. */
export function getMotionEventListenerCountForTests(): number {
  return totalListeners
}

/** Resets internal motion event registry (for tests). */
export function resetMotionEventsStateForTests(): void {
  handlersBySurface.clear()
  totalListeners = 0
  nativeListenerActive = false
  boundRuntime = undefined
}
