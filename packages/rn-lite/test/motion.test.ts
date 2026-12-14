import { afterEach, describe, expect, test } from 'bun:test'
import {
  getMotionEventListenerCountForTests,
  MOTION_EVENT_PROP_KEYS,
  NucMotionEventKind,
  resetMotion,
  resetMotionEventsStateForTests,
  type AnimationEvent,
  type NativeMotionEventRecord,
  type TransitionEvent,
} from '@nucss/rn-shared/native/motionEvents'
import { NUC_RN_JSI_ABI_VERSION, type NucRnRuntime } from '@nucss/rn-shared/native/nativeRuntime'
import type { RnPrivateInterface } from '@nucss/rn-shared/native/privateInterface'
import { transformNucProps } from '@nucss/rn-shared/native/props'
import { installRnLiteRuntime, patchViewConfig } from '@nucss/rn-shared/native/runtime'

interface MotionMaskCall {
  tag: number
  surfaceId: number
  wrapper: unknown
  mask: number
}

interface ResetCall {
  args: unknown[]
}

function createMotionMockRuntime(): {
  runtime: NucRnRuntime
  maskCalls: MotionMaskCall[]
  listenerActiveStates: boolean[]
  resetCalls: ResetCall[]
} {
  const maskCalls: MotionMaskCall[] = []
  const listenerActiveStates: boolean[] = []
  const resetCalls: ResetCall[] = []

  const runtime: NucRnRuntime = {
    abiVersion: NUC_RN_JSI_ABI_VERSION,
    registerStyles: () => true,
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
    setNodeMotionEvents: (tag, surfaceId, wrapper, mask) => {
      if (mask < 0) {
        const w = wrapper as { surfaceId?: number; tag?: number } | null
        if (w && typeof w.tag === 'number') {
          return { surfaceId: w.surfaceId ?? 1, tag: w.tag }
        }
        return tag > 0 ? { surfaceId, tag } : null
      }
      maskCalls.push({ tag, surfaceId, wrapper, mask })
      if (tag > 0) {
        return { surfaceId, tag }
      }
      const w = wrapper as { surfaceId?: number; tag?: number } | null
      if (w && typeof w.tag === 'number') {
        return { surfaceId: w.surfaceId ?? 1, tag: w.tag }
      }
      return null
    },
    setMotionEventsListenerActive: (active) => {
      listenerActiveStates.push(active)
    },
    resetMotion: (...args: unknown[]) => {
      resetCalls.push({ args })
      return true
    },
    getMotionMetrics: () => ({
      wakeMode: 0,
      activeNodes: 0,
      totalTicks: 0,
      visualFrames: 0,
      layoutFrames: 0,
      finalSyncs: 0,
      eventsDispatched: 0,
    }),
  }

  return { runtime, maskCalls, listenerActiveStates, resetCalls }
}

function invokeGlobalMotionBatch(batch: NativeMotionEventRecord[]): void {
  const cb = (globalThis as Record<string, unknown>).__nucRnMotionEventsCallback as
    | ((records: readonly NativeMotionEventRecord[]) => void)
    | undefined
  expect(typeof cb).toBe('function')
  cb!(batch)
}

afterEach(() => {
  resetMotionEventsStateForTests()
  delete (globalThis as Record<string, unknown>).__nucRn
  delete (globalThis as Record<string, unknown>).__nucRnMotionEventsCallback
})

describe('motion props identity & React.memo preservation', () => {
  test('transformNucProps preserves exact reference when only motion event props are passed', () => {
    const onTransitionEnd = () => {}
    const props = { testID: 'card', onTransitionEnd }
    expect(transformNucProps(props)).toBe(props)
  })

  test('viewConfig registers custom diff/process attribute config for all 8 motion events', () => {
    const vc = patchViewConfig({ validAttributes: { style: true } })
    for (const key of MOTION_EVENT_PROP_KEYS) {
      const cfg = vc?.validAttributes?.[key] as
        | { diff: (a: unknown, b: unknown) => boolean; process: (v: unknown) => unknown }
        | undefined
      expect(typeof cfg?.diff).toBe('function')
      expect(typeof cfg?.process).toBe('function')
      const fn1 = () => {}
      const fn2 = () => {}
      expect(cfg!.diff(fn1, fn1)).toBe(false)
      expect(cfg!.diff(fn1, fn2)).toBe(true)
      expect(cfg!.process(fn1)).toBe(fn1)
    }
  })
})

describe('Fabric runtime motion wiring & zero JS function RawProps guarantee', () => {
  for (const arity of [2, 3]) {
    test(`Android capture follows a motion-only children and props clone (${arity} arguments)`, () => {
      const { runtime, maskCalls } = createMotionMockRuntime()
      const captures: unknown[][] = []
      const forwarded: unknown[][] = []
      const handled: string[] = []
      Object.assign(runtime, { __captureMount: (...args: unknown[]) => captures.push(args) })
      const childrenOnly = (previous: unknown) => ({ previous, tag: 42, surfaceId: 7 })
      const rpi: RnPrivateInterface = {
        fabricUIManager: {
          createNode: (tag, _name, surfaceId) => ({ tag, surfaceId }),
          cloneNodeWithNewChildren: childrenOnly,
          cloneNodeWithNewChildrenAndProps: (...args) => {
            forwarded.push(args)
            return { tag: 42, surfaceId: 7 }
          },
          cloneNodeWithNewProps: () => {
            throw new Error('motion alone must reuse the existing props wrapper')
          },
        },
      }
      expect(installRnLiteRuntime({ privateInterface: rpi, runtime })).toBe(true)
      const fabric = rpi.fabricUIManager!
      const source = fabric.createNode!(42, 'RCTView', 7, { testID: 'sample' }, null)
      const cloneChildren = fabric.cloneNodeWithNewChildren
      expect(cloneChildren).toBe(childrenOnly)
      if (typeof cloneChildren !== 'function') throw new Error('missing children clone')
      const prev: unknown = cloneChildren(source)
      expect(fabric.cloneNodeWithNewProps!(prev, {
        onAnimationStart: () => handled.push('start'),
      })).toBe(prev)
      expect(captures).toEqual([[source]])
      const children = [{}]
      const args = arity === 2 ? [prev] : [prev, children]
      const next = fabric.cloneNodeWithNewChildrenAndProps!(...args, {
        onAnimationEnd: () => handled.push('end'),
      })
      expect(forwarded).toEqual([[...args, {}]])
      if (arity === 3) expect(forwarded[0]![1]).toBe(children)
      expect(maskCalls[1]!.wrapper).toBe(next)
      expect(maskCalls[1]!.mask).toBe(NucMotionEventKind.AnimationStart | NucMotionEventKind.AnimationEnd)
      invokeGlobalMotionBatch([
        { surfaceId: 7, tag: 42, kind: NucMotionEventKind.AnimationStart, name: 'a', elapsedTime: 0 },
        { surfaceId: 7, tag: 42, kind: NucMotionEventKind.AnimationEnd, name: 'a', elapsedTime: 1 },
      ])
      expect(handled).toEqual(['start', 'end'])
      expect(captures).toHaveLength(2)
      expect(captures[1]![0]).toBe(next)
      expect(captures[1]![1]).toBe(prev)
      expect(captures[1]![2]).toBe(forwarded[0]![arity - 1])
    })
  }

  test('never forwards JS functions into Fabric createNode/cloneNode and merges partial updates', () => {
    const receivedPayloads: Array<Record<string, unknown> | null> = []
    const { runtime, maskCalls, listenerActiveStates } = createMotionMockRuntime()

    const rpi: RnPrivateInterface = {
      fabricUIManager: {
        createNode: (tag, _viewName, surfaceId, props) => {
          receivedPayloads.push(props)
          return { tag, surfaceId }
        },
        cloneNodeWithNewProps: (wrapper, props) => {
          receivedPayloads.push(props)
          return wrapper
        },
        cloneNodeWithNewChildrenAndProps: (wrapper, _children, props) => {
          receivedPayloads.push((props ?? null) as Record<string, unknown> | null)
          return wrapper
        },
      },
    }

    expect(installRnLiteRuntime({ privateInterface: rpi, runtime })).toBe(true)

    const receivedEvents: Array<TransitionEvent | AnimationEvent> = []
    const onTransitionEnd = (ev: TransitionEvent) => receivedEvents.push(ev)
    const onAnimationStart = (ev: AnimationEvent) => receivedEvents.push(ev)

    const wrapper = rpi.fabricUIManager!.createNode!(
      42,
      'RCTView',
      7,
      { className: 'card', onTransitionEnd, onAnimationStart },
      null,
    )

    // Verify zero JS functions and zero nucss-only keys reached Fabric createNode.
    expect(receivedPayloads).toHaveLength(1)
    expect(receivedPayloads[0]).toBeNull()

    expect(maskCalls).toHaveLength(1)
    expect(maskCalls[0]!.tag).toBe(42)
    expect(maskCalls[0]!.surfaceId).toBe(7)
    expect(maskCalls[0]!.mask).toBe(
      NucMotionEventKind.TransitionEnd | NucMotionEventKind.AnimationStart,
    )
    expect(listenerActiveStates).toEqual([true])
    expect(getMotionEventListenerCountForTests()).toBe(1)

    // Dispatch events through non-enumerable global callback.
    expect(Object.keys(globalThis)).not.toContain('__nucRnMotionEventsCallback')
    invokeGlobalMotionBatch([
      {
        surfaceId: 7,
        tag: 42,
        kind: NucMotionEventKind.TransitionEnd,
        name: 'opacity',
        elapsedTime: 0.25,
      },
      {
        surfaceId: 7,
        tag: 42,
        kind: NucMotionEventKind.AnimationStart,
        name: 'pulse',
        elapsedTime: 0,
      },
    ])
    expect(receivedEvents).toEqual([
      { propertyName: 'opacity', elapsedTime: 0.25 },
      { animationName: 'pulse', elapsedTime: 0 },
    ])

    // Partial update: replace ONLY onTransitionEnd; onAnimationStart must stay registered!
    let updatedCalled = false
    rpi.fabricUIManager!.cloneNodeWithNewProps!(wrapper, {
      className: 'card-active',
      onTransitionEnd: () => {
        updatedCalled = true
      },
    })
    expect(receivedPayloads[1]).toEqual({ className: 'card-active' })
    expect(maskCalls[1]!.mask).toBe(
      NucMotionEventKind.TransitionEnd | NucMotionEventKind.AnimationStart,
    )

    invokeGlobalMotionBatch([
      {
        surfaceId: 7,
        tag: 42,
        kind: NucMotionEventKind.TransitionEnd,
        name: 'transform',
        elapsedTime: 0.3,
      },
    ])
    expect(updatedCalled).toBe(true)

    // Clear both handlers via cloneNodeWithNewChildrenAndProps (React diff sends null).
    rpi.fabricUIManager!.cloneNodeWithNewChildrenAndProps!(wrapper, [], {
      onTransitionEnd: null,
      onAnimationStart: null,
    })
    expect(receivedPayloads[2]).toEqual({})
    expect(maskCalls[2]!.mask).toBe(0)
    expect(getMotionEventListenerCountForTests()).toBe(0)
    expect(listenerActiveStates).toEqual([true, false])
  })

  test('handles unmount cleanup records (single tag and full surface)', () => {
    const { runtime, listenerActiveStates } = createMotionMockRuntime()
    ;(globalThis as Record<string, unknown>).__nucRn = runtime

    const rpi: RnPrivateInterface = {
      fabricUIManager: {
        createNode: (tag, _viewName, surfaceId) => ({ tag, surfaceId }),
      },
    }
    installRnLiteRuntime({ privateInterface: rpi, runtime })

    rpi.fabricUIManager!.createNode!(10, 'RCTView', 1, { onTransitionRun: () => {} }, null)
    rpi.fabricUIManager!.createNode!(11, 'RCTView', 1, { onAnimationIteration: () => {} }, null)
    rpi.fabricUIManager!.createNode!(20, 'RCTView', 2, { onAnimationEnd: () => {} }, null)
    expect(getMotionEventListenerCountForTests()).toBe(3)

    // Single node unmount cleanup.
    invokeGlobalMotionBatch([
      { surfaceId: 1, tag: 10, kind: NucMotionEventKind.None, elapsedTime: 0 },
    ])
    expect(getMotionEventListenerCountForTests()).toBe(2)

    // Full surface 1 cleanup.
    invokeGlobalMotionBatch([
      { surfaceId: 1, tag: 0, kind: NucMotionEventKind.None, elapsedTime: 0 },
    ])
    expect(getMotionEventListenerCountForTests()).toBe(1)

    // Last surface cleanup disables native listener flag.
    invokeGlobalMotionBatch([
      { surfaceId: 2, tag: 0, kind: NucMotionEventKind.None, elapsedTime: 0 },
    ])
    expect(getMotionEventListenerCountForTests()).toBe(0)
    expect(listenerActiveStates).toEqual([true, false])
  })

  test('isolates throwing event handlers in dispatchBatch and skips ShadowNode clone for motion-only updates', () => {
    const { runtime } = createMotionMockRuntime()
    ;(globalThis as Record<string, unknown>).__nucRn = runtime

    let clonePropsCount = 0
    const rpi: RnPrivateInterface = {
      fabricUIManager: {
        createNode: (tag, _viewName, surfaceId) => ({ tag, surfaceId }),
        cloneNodeWithNewProps: (wrapper) => {
          clonePropsCount += 1
          return { ...(wrapper as object), cloned: true }
        },
      },
    }
    installRnLiteRuntime({ privateInterface: rpi, runtime })

    let secondHandlerCalled = false
    const w1 = rpi.fabricUIManager!.createNode!(
      10,
      'RCTView',
      1,
      {
        onTransitionEnd: () => {
          throw new Error('handler boom')
        },
      },
      null,
    )
    rpi.fabricUIManager!.createNode!(
      11,
      'RCTView',
      1,
      {
        onTransitionEnd: () => {
          secondHandlerCalled = true
        },
      },
      null,
    )

    // Motion-only update in cloneNodeWithNewProps must NOT allocate a new ShadowNode clone!
    const w1Updated = rpi.fabricUIManager!.cloneNodeWithNewProps!(w1, {
      onTransitionEnd: () => {
        throw new Error('updated handler boom')
      },
    })
    expect(w1Updated).toBe(w1)
    expect(clonePropsCount).toBe(0)

    // Throwing handler on tag 10 must not block tag 11's handler or cleanup record in same batch.
    const origReportError = (globalThis as Record<string, unknown>).reportError
    const reported: unknown[] = []
    ;(globalThis as Record<string, unknown>).reportError = (err: unknown) => reported.push(err)
    try {
      invokeGlobalMotionBatch([
        { surfaceId: 1, tag: 10, kind: NucMotionEventKind.TransitionEnd, name: 'opacity', elapsedTime: 0.2 },
        { surfaceId: 1, tag: 11, kind: NucMotionEventKind.TransitionEnd, name: 'opacity', elapsedTime: 0.2 },
        { surfaceId: 1, tag: 10, kind: NucMotionEventKind.None, elapsedTime: 0 },
      ])
    } finally {
      if (origReportError === undefined) {
        delete (globalThis as Record<string, unknown>).reportError
      } else {
        ;(globalThis as Record<string, unknown>).reportError = origReportError
      }
    }

    expect(reported).toHaveLength(1)
    expect(secondHandlerCalled).toBe(true)
    expect(getMotionEventListenerCountForTests()).toBe(1)
  })

  test('stripNucPropsOnCreate forwards null for className + motion handlers and preserves both meta and motion bindings', () => {
    const receivedPayloads: Array<Record<string, unknown> | null> = []
    const metaClasses: Array<string | null> = []
    const { runtime, maskCalls } = createMotionMockRuntime()
    runtime.setNodeMeta = (_t, _s, _r, _w, cls) => {
      metaClasses.push(cls)
    }

    const rpi: RnPrivateInterface = {
      fabricUIManager: {
        createNode: (tag, _viewName, surfaceId, props) => {
          receivedPayloads.push(props)
          return { tag, surfaceId }
        },
        cloneNodeWithNewProps: (wrapper) => wrapper,
        cloneNodeWithNewChildrenAndProps: (wrapper) => wrapper,
      },
    }

    expect(
      installRnLiteRuntime({ privateInterface: rpi, runtime, stripNucPropsOnCreate: true }),
    ).toBe(true)

    const onTransitionEnd = () => {}
    rpi.fabricUIManager!.createNode!(51, 'NucCssView', 1, { className: 'fade', onTransitionEnd }, null)
    expect(receivedPayloads[0]).toBeNull()
    expect(metaClasses).toEqual(['fade'])
    expect(maskCalls[0]!.mask).toBe(NucMotionEventKind.TransitionEnd)

    rpi.fabricUIManager!.createNode!(
      52,
      'NucCssView',
      1,
      { className: 'fade', testID: 'm52', onTransitionEnd },
      null,
    )
    expect(receivedPayloads[1]).toEqual({ testID: 'm52' })
    expect(metaClasses).toEqual(['fade', 'fade'])
    expect(maskCalls[1]!.mask).toBe(NucMotionEventKind.TransitionEnd)
  })
})

describe('resetMotion()', () => {
  test('returns false when native runtime is absent or target is unmounted', () => {
    expect(resetMotion(null)).toBe(false)
    expect(resetMotion({ current: null })).toBe(false)

    const { runtime } = createMotionMockRuntime()
    ;(globalThis as Record<string, unknown>).__nucRn = runtime
    expect(resetMotion(null)).toBe(false)
    expect(resetMotion({ current: null })).toBe(false)
  })

  test('dispatches wrapper, surface+tag, and numeric tag targets with subtree flag', () => {
    const { runtime, resetCalls } = createMotionMockRuntime()
    ;(globalThis as Record<string, unknown>).__nucRn = runtime

    const shadowNode = { opaque: 'wrapper' }
    const refWithWrapper = {
      current: {
        __internalInstanceHandle: {
          stateNode: { node: shadowNode },
        },
      },
    }
    expect(resetMotion(refWithWrapper)).toBe(true)
    expect(resetMotion(refWithWrapper, { subtree: true })).toBe(true)
    expect(resetMotion({ surfaceId: 3, tag: 99 }, { subtree: true })).toBe(true)
    expect(resetMotion(123)).toBe(true)

    expect(resetCalls).toEqual([
      { args: [shadowNode, false] },
      { args: [shadowNode, true] },
      { args: [99, 3, true] },
      { args: [123, false] },
    ])
  })
})
