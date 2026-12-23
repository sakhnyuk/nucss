import { afterEach, describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  NUC_INLINE_KEYS_DELTA_PREFIX,
  NUC_RN_JSI_ABI_VERSION,
  NucInlineFlag,
  tryGetNativeRuntime,
  type NucRnRuntime,
} from '@nucss/rn-shared/native/nativeRuntime'
import {
  RN_PRIVATE_INTERFACE_PATHS,
  resolveRnPrivateInterface,
  type RnPrivateInterface,
} from '@nucss/rn-shared/native/privateInterface'
import {
  NUC_ATTRS_PROP,
  NUC_INLINE_FLAGS_PROP,
  NUC_INLINE_KEYS_PROP,
  NUC_STYLE_CLASS_PROP,
  NUC_STYLE_INLINE_FLAGS_PROP,
  NUC_STYLE_INLINE_KEYS_PROP,
  NUC_STYLE_VARS_PROP,
  NUC_VARS_PROP,
} from '@nucss/rn-shared/native/props'
import {
  B1_INSTALLED_SYMBOL,
  INLINE_COMPONENT_PROP_KEYS,
  INLINE_STYLE_PROP_KEYS,
  flushPendingNodeMeta,
  installRnLiteRuntime,
  patchViewConfig,
  resetNodeMetaBatchStateForTests,
} from '@nucss/rn-shared/native/runtime'

interface MetaCall {
  tag: number
  surfaceId: number
  revision: number
  shadowNodeWrapper: unknown
  className: string | null
  attrsEncoded: string | null
  inlineVarsEncoded: string | null
  inlineFlags: number
  inlineStyleKeys: string | null
}

function createMockRuntime(): { runtime: NucRnRuntime; calls: MetaCall[]; events: string[] } {
  const calls: MetaCall[] = []
  const events: string[] = []
  const runtime: NucRnRuntime = {
    abiVersion: NUC_RN_JSI_ABI_VERSION,
    registerStyles: () => true,
    setNodeMeta: (
      tag,
      surfaceId,
      revision,
      shadowNodeWrapper,
      className,
      attrsEncoded,
      inlineVarsEncoded,
      inlineFlags,
      inlineStyleKeys,
    ) => {
      events.push('setNodeMeta')
      calls.push({
        tag,
        surfaceId,
        revision,
        shadowNodeWrapper,
        className,
        attrsEncoded,
        inlineVarsEncoded,
        inlineFlags,
        inlineStyleKeys,
      })
    },
    setRootAttr: () => {},
    setEnvironment: () => {},
    setSafeAreaInsets: () => {},
    getMetrics: () => ({
      abiVersion: NUC_RN_JSI_ABI_VERSION,
      ruleCount: 0,
      surfaceCount: 0,
      nodeCount: 0,
      metaCount: calls.length,
      lastCommits: [],
    }),
  }
  return { runtime, calls, events }
}

function createMockPrivateInterface(events: string[]): {
  rpi: RnPrivateInterface
  createCount: () => number
  cloneCount: () => number
} {
  let creates = 0
  let clones = 0
  const configs = new Map<string, { validAttributes?: Record<string, unknown> }>()
  configs.set('RCTView', { validAttributes: { nativeID: true, opacity: true } })

  const rpi: RnPrivateInterface = {
    ReactNativeViewConfigRegistry: {
      get(name: string) {
        return configs.get(name)
      },
      register(name: string, cb: () => { validAttributes?: Record<string, unknown> }) {
        const cfg = cb()
        configs.set(name, cfg)
        return name
      },
    },
    fabricUIManager: {
      createNode(tag, viewName, surfaceId) {
        creates += 1
        events.push('origCreateNode')
        return { kind: 'ShadowNodeWrapper', tag, viewName, surfaceId, seq: creates }
      },
      cloneNodeWithNewProps(wrapper) {
        clones += 1
        events.push('origCloneNodeWithNewProps')
        return { kind: 'ClonedWrapper', prev: wrapper, seq: clones }
      },
      cloneNodeWithNewChildrenAndProps(wrapper) {
        clones += 1
        events.push('origCloneNodeWithNewChildrenAndProps')
        return { kind: 'ClonedChildrenWrapper', prev: wrapper, seq: clones }
      },
    },
  }
  return { rpi, createCount: () => creates, cloneCount: () => clones }
}

afterEach(() => {
  resetNodeMetaBatchStateForTests()
  delete (globalThis as { nativeFabricUIManager?: unknown }).nativeFabricUIManager
  delete (globalThis as { __nucRn?: unknown }).__nucRn
})

describe('B1 runtime installer (RN Fabric & Fast Refresh)', () => {
  test('Android prepared text can gain selection after creation without changing Fabric families', () => {
    const { runtime, events } = createMockRuntime()
    const { rpi } = createMockPrivateInterface(events)
    const fabric = rpi.fabricUIManager!
    const globals = globalThis as { __nucRn?: NucRnRuntime }
    globals.__nucRn = runtime
    expect(installRnLiteRuntime({ privateInterface: rpi })).toBe(true)
    const create = (name: string, props: Record<string, unknown> | null = null) =>
      fabric.createNode!(events.length * 2 + 1, name, 1, props, null)
    expect(create('RCTText')).toMatchObject({ viewName: 'RCTText' })
    globals.__nucRn = Object.assign(createMockRuntime().runtime, { __useSelectableText: true })
    for (const props of [null, { accessible: true }, { className: 'label' }, { selectable: false }]) {
      const text = create('RCTText', props)
      expect(text).toMatchObject({ viewName: 'RCTSelectableText' })
      expect(fabric.cloneNodeWithNewProps!(text, { className: 'select' })).toMatchObject({ prev: text })
    }
    for (const name of ['RCTRawText', 'RCTVirtualText', 'RCTSelectableText', 'AndroidTextInput', 'RCTView']) {
      expect(create(name)).toMatchObject({ viewName: name })
    }
    globals.__nucRn = runtime
    expect(create('RCTText', { className: 'label' })).toMatchObject({ viewName: 'RCTText' })
  })

  test('private Android capture follows the actual Fabric wrappers and forwarded keys', () => {
    const { runtime, events } = createMockRuntime()
    const { rpi, createCount, cloneCount } = createMockPrivateInterface(events)
    const fabric = rpi.fabricUIManager!
    const captures: unknown[][] = []
    let reads = 0
    Object.defineProperty(runtime, '__captureMount', {
      get() {
        reads++
        return (...args: unknown[]) => captures.push(args)
      },
    })
    const childrenOnly = (previous: unknown) => ({ previous })
    fabric.cloneNodeWithNewChildren = childrenOnly
    expect(installRnLiteRuntime({ privateInterface: rpi, runtime })).toBe(true)
    const created = fabric.createNode!(1, 'RCTView', 1, null, null)
    const css = fabric.createNode!(3, 'NucCssView', 1, { className: 'card' }, null)
    fabric.createNode!(5, 'RCTRawText', 1, { text: 'x' }, null)
    const image = fabric.createNode!(7, 'RCTImageView', 1, { accessible: true }, null)
    expect(captures).toEqual([[created], [css], [image]])
    const cloneChildren = fabric.cloneNodeWithNewChildren
    expect(cloneChildren).toBe(childrenOnly)
    if (typeof cloneChildren !== 'function') throw new Error('missing Fabric children clone')
    const child: unknown = cloneChildren(created)
    expect(fabric.cloneNodeWithNewProps!(child, { onAnimationStart: () => {} })).toBe(child)
    expect(captures).toHaveLength(3)
    const late = fabric.cloneNodeWithNewProps!(child, { className: 'late', onAnimationStart: () => {} })
    const next = fabric.cloneNodeWithNewChildrenAndProps!(late, [], { opacity: null })
    expect(captures[3]).toEqual([late, child, { className: 'late' }])
    expect(captures[4]).toEqual([next, late, { opacity: null }])
    expect(captures[3]![0]).toBe(late)
    expect(captures[4]![1]).toBe(late)
    expect(createCount()).toBe(4)
    expect(cloneCount()).toBe(2)
    expect(reads).toBe(1)
  })

  test('captures scroll wrappers before the first class without adding children-only calls', () => {
    const { runtime, events } = createMockRuntime()
    const { rpi } = createMockPrivateInterface(events)
    const fabric = rpi.fabricUIManager!
    const captures: unknown[][] = []
    Object.assign(runtime, { __captureMount: (...args: unknown[]) => captures.push(args) })
    const children = (node: unknown) => ({ node })
    fabric.cloneNodeWithNewChildren = children
    expect(installRnLiteRuntime({ privateInterface: rpi, runtime })).toBe(true)
    const vertical = fabric.createNode!(1, 'RCTScrollView', 1, null, null)
    const horizontal = fabric.createNode!(3, 'AndroidHorizontalScrollView', 1, { horizontal: true }, null)
    const plain = fabric.createNode!(5, 'ScrollView', 1, {}, null)
    const clone = fabric.cloneNodeWithNewChildren
    expect(clone).toBe(children)
    if (typeof clone !== 'function') throw new Error('missing children clone')
    const child: unknown = clone(vertical)
    const late = fabric.cloneNodeWithNewProps!(child, { className: 'card' })
    expect(captures).toEqual([[vertical], [horizontal], [plain], [late, child, { className: 'card' }]])
  })

  test('native checks the descriptor for real hosts and skips virtual text', () => {
    const { runtime, events } = createMockRuntime()
    const { rpi } = createMockPrivateInterface(events)
    const captures: unknown[][] = []
    Object.assign(runtime, { __captureMount: (...args: unknown[]) => captures.push(args) })
    expect(installRnLiteRuntime({ privateInterface: rpi, runtime })).toBe(true)
    const fabric = rpi.fabricUIManager!
    let tag = 1
    const create = (name: string) => fabric.createNode!(tag += 2, name, 1, null, null)
    const nodes = ['RCTText', 'Paragraph', 'AndroidTextInput', 'RNCSafeAreaView',
      'RNSVGSvgViewAndroid', 'UnknownNativeHost'].map(create)
    for (const name of ['RawText', 'RCTRawText', 'VirtualText', 'RCTVirtualText', 'Text']) create(name)
    expect(captures).toEqual(nodes.map(node => [node]))
  })

  test('plain trees pay one capture per create or props clone, none after rebinding to old native', () => {
    const { runtime, events } = createMockRuntime()
    const { rpi } = createMockPrivateInterface(events)
    let calls = 0
    const globals = globalThis as { __nucRn?: NucRnRuntime }
    globals.__nucRn = Object.assign(runtime, { __captureMount: () => { calls++ } })
    expect(installRnLiteRuntime({ privateInterface: rpi })).toBe(true)
    const fabric = rpi.fabricUIManager!
    for (let i = 0; i < 1000; i++) {
      const node = fabric.createNode!(2 * i + 1, i % 2 ? 'RCTScrollView' : 'RCTView', 1, { accessible: true }, null)
      fabric.cloneNodeWithNewProps!(node, { accessibilityLabel: 'updated' })
    }
    expect(calls).toBe(2000)
    globals.__nucRn = createMockRuntime().runtime
    const node = fabric.createNode!(2001, 'RCTView', 1, null, null)
    expect(fabric.cloneNodeWithNewProps!(node, { opacity: 0.5 })).toBeDefined()
    expect(calls).toBe(2000)
    globals.__nucRn = runtime
    fabric.createNode!(2003, 'View', 1, null, null)
    expect(calls).toBe(2001)
  })

  test('resolves RN 0.88+ path first and falls back to RN 0.86–0.87 path with clear error if neither exists', () => {
    const tried88: string[] = []
    const mock88: RnPrivateInterface = { fabricUIManager: {} }
    const resolved88 = resolveRnPrivateInterface((id) => {
      tried88.push(id)
      if (id === RN_PRIVATE_INTERFACE_PATHS[0]) return mock88
      throw new Error('not found')
    })
    expect(resolved88).toBe(mock88)
    expect(tried88).toEqual(['react-native/react-private-interface'])

    const tried86: string[] = []
    const mock86: RnPrivateInterface = { fabricUIManager: {} }
    const resolved86 = resolveRnPrivateInterface((id) => {
      tried86.push(id)
      if (id === RN_PRIVATE_INTERFACE_PATHS[1]) return { default: mock86 }
      throw new Error('not found')
    })
    expect(resolved86).toBe(mock86)
    expect(tried86).toEqual([
      'react-native/react-private-interface',
      'react-native/Libraries/ReactPrivate/ReactNativePrivateInterface',
    ])

    expect(() =>
      resolveRnPrivateInterface(() => {
        throw new Error('module missing')
      }),
    ).toThrow(/React Native >=0\.86\.3 <0\.90\.0/)
  })

  test('whitelists className and __nuc* attributes without mutating nativeID or global.nativeFabricUIManager', () => {
    const sentinelGlobalFabric = Object.freeze({ createNode: () => 'untouched' })
    ;(globalThis as { nativeFabricUIManager?: unknown }).nativeFabricUIManager = sentinelGlobalFabric

    const { runtime, events } = createMockRuntime()
    const { rpi } = createMockPrivateInterface(events)

    expect(installRnLiteRuntime({ privateInterface: rpi, runtime })).toBe(true)
    expect((globalThis as { nativeFabricUIManager?: unknown }).nativeFabricUIManager).toBe(
      sentinelGlobalFabric,
    )

    const viewCfg = rpi.ReactNativeViewConfigRegistry!.get!('RCTView')!
    expect(viewCfg.validAttributes?.nativeID).toBe(true)
    expect(viewCfg.validAttributes?.className).toBe(true)
    expect(viewCfg.validAttributes?.[NUC_ATTRS_PROP]).toBe(true)
    expect(viewCfg.validAttributes?.[NUC_VARS_PROP]).toBe(true)
    expect(viewCfg.validAttributes?.[NUC_INLINE_FLAGS_PROP]).toBe(true)
    expect(viewCfg.validAttributes?.[NUC_INLINE_KEYS_PROP]).toBe(true)

    // Frozen validAttributes are cloned cleanly without throwing.
    const frozenCfg = patchViewConfig({
      validAttributes: Object.freeze({ nativeID: true }),
    })
    expect(frozenCfg?.validAttributes?.nativeID).toBe(true)
    expect(frozenCfg?.validAttributes?.className).toBe(true)

    // Newly registered view configs also get patched.
    rpi.ReactNativeViewConfigRegistry!.register!('CustomView', () => ({
      validAttributes: { nativeID: true },
    }))
    expect(rpi.ReactNativeViewConfigRegistry!.get!('CustomView')?.validAttributes?.className).toBe(true)
  })

  test('calls setNodeMeta AFTER origCreateNode and origClone* with the returned ShadowNodeWrapper (Req #2)', () => {
    const { runtime, calls, events } = createMockRuntime()
    const { rpi } = createMockPrivateInterface(events)
    installRnLiteRuntime({ privateInterface: rpi, runtime })

    const createdWrapper = rpi.fabricUIManager!.createNode!(
      42,
      'RCTView',
      11,
      {
        className: 'card',
        [NUC_ATTRS_PROP]: 'data-open\x1etrue',
        [NUC_VARS_PROP]: '--accent\x1e#0a84ff',
        [NUC_INLINE_FLAGS_PROP]: NucInlineFlag.HasInlineStyle | NucInlineFlag.ExplicitColor,
        [NUC_INLINE_KEYS_PROP]: 'backgroundColor,color',
      },
      null,
    )

    // Order must be: origCreateNode FIRST, then setNodeMeta with the new ShadowNodeWrapper.
    expect(events).toEqual(['origCreateNode', 'setNodeMeta'])
    expect(calls.length).toBe(1)
    expect(calls[0]).toMatchObject({
      tag: 42,
      surfaceId: 11,
      shadowNodeWrapper: createdWrapper,
      className: 'card',
      attrsEncoded: 'data-open\x1etrue',
      inlineVarsEncoded: '--accent\x1e#0a84ff',
      inlineFlags: NucInlineFlag.HasInlineStyle | NucInlineFlag.ExplicitColor,
      inlineStyleKeys: 'backgroundColor,color',
    })

    // Partial update via cloneNodeWithNewProps: clears className (`""`), leaves others unchanged (`null` / `-1`).
    events.length = 0
    const clonedWrapper = rpi.fabricUIManager!.cloneNodeWithNewProps!(createdWrapper, {
      className: null,
    })
    expect(events).toEqual(['origCloneNodeWithNewProps', 'setNodeMeta'])
    expect(calls[1]).toMatchObject({
      tag: 0,
      surfaceId: 0,
      shadowNodeWrapper: clonedWrapper,
      className: '',
      attrsEncoded: null,
      inlineVarsEncoded: null,
      inlineFlags: -1,
      inlineStyleKeys: null,
    })
    expect(calls[1]!.revision).toBeGreaterThan(calls[0]!.revision)

    // cloneNodeWithNewChildrenAndProps (3-arg Fabric signature).
    events.length = 0
    const clonedChildrenWrapper = rpi.fabricUIManager!.cloneNodeWithNewChildrenAndProps!(
      clonedWrapper,
      [],
      { className: 'card active' },
    )
    expect(events).toEqual(['origCloneNodeWithNewChildrenAndProps', 'setNodeMeta'])
    expect(calls[2]).toMatchObject({
      shadowNodeWrapper: clonedChildrenWrapper,
      className: 'card active',
      inlineFlags: -1,
    })
  })

  test('is idempotent across Fast Refresh via Symbol.for(nucss.rnLite.b1Installed)', () => {
    const { runtime, calls, events } = createMockRuntime()
    const { rpi, createCount } = createMockPrivateInterface(events)

    expect(installRnLiteRuntime({ privateInterface: rpi, runtime })).toBe(true)
    expect((rpi as Record<symbol, unknown>)[B1_INSTALLED_SYMBOL]).toBe(true)

    const wrappedCreate = rpi.fabricUIManager!.createNode
    // Re-running installer after Fast Refresh must not double-wrap.
    expect(installRnLiteRuntime({ privateInterface: rpi, runtime })).toBe(true)
    expect(rpi.fabricUIManager!.createNode).toBe(wrappedCreate)

    rpi.fabricUIManager!.createNode!(1, 'RCTView', 1, { className: 'once' }, null)
    expect(createCount()).toBe(1)
    expect(calls.length).toBe(1)
  })

  test('handles frozen namespace wrappers, sealed objects, and new Fast Refresh wrappers without throwing or double-wrapping', () => {
    const { runtime, calls, events } = createMockRuntime()
    const { rpi, createCount } = createMockPrivateInterface(events)

    // Seal fabric & registry and freeze the ESM namespace wrapper around them.
    const sealedRegistry = Object.seal(rpi.ReactNativeViewConfigRegistry!)
    const sealedFabric = Object.seal(rpi.fabricUIManager!)
    const frozenNs1 = Object.freeze({
      ReactNativeViewConfigRegistry: sealedRegistry,
      fabricUIManager: sealedFabric,
    })

    expect(installRnLiteRuntime({ privateInterface: frozenNs1, runtime })).toBe(true)
    const wrappedGet = sealedRegistry.get
    const wrappedCreate = sealedFabric.createNode

    // Simulate Fast Refresh producing a brand-new frozen namespace object around the same objects.
    const frozenNs2 = Object.freeze({
      ReactNativeViewConfigRegistry: sealedRegistry,
      fabricUIManager: sealedFabric,
    })
    expect(installRnLiteRuntime({ privateInterface: frozenNs2, runtime })).toBe(true)
    expect(sealedRegistry.get).toBe(wrappedGet)
    expect(sealedFabric.createNode).toBe(wrappedCreate)

    sealedFabric.createNode!(7, 'RCTView', 1, { className: 'frozen-once' }, null)
    expect(createCount()).toBe(1)
    expect(calls.length).toBe(1)
  })

  test('does not patch ReactNativeViewConfigRegistry when fabricUIManager is undefined', () => {
    const { runtime, events } = createMockRuntime()
    const { rpi } = createMockPrivateInterface(events)
    const origGet = rpi.ReactNativeViewConfigRegistry!.get
    const origRegister = rpi.ReactNativeViewConfigRegistry!.register

    const withoutFabric: RnPrivateInterface = {
      ReactNativeViewConfigRegistry: rpi.ReactNativeViewConfigRegistry,
      fabricUIManager: undefined,
    }
    expect(installRnLiteRuntime({ privateInterface: withoutFabric, runtime })).toBe(false)
    expect(rpi.ReactNativeViewConfigRegistry!.get).toBe(origGet)
    expect(rpi.ReactNativeViewConfigRegistry!.register).toBe(origRegister)

    // Subsequent call once fabricUIManager is present patches registry cleanly once.
    expect(installRnLiteRuntime({ privateInterface: rpi, runtime })).toBe(true)
    const wrappedGet = rpi.ReactNativeViewConfigRegistry!.get
    expect(wrappedGet).not.toBe(origGet)
    expect(installRnLiteRuntime({ privateInterface: rpi, runtime })).toBe(true)
    expect(rpi.ReactNativeViewConfigRegistry!.get).toBe(wrappedGet)
  })

  test('patches validAttributes.style with __nucStyle* keys (including frozen objects) and merges them in dispatchNodeMeta', () => {
    const frozenStyleAttrs = Object.freeze({ padding: true, flexDirection: true })
    const frozenCfg = patchViewConfig({
      validAttributes: Object.freeze({
        nativeID: true,
        style: frozenStyleAttrs,
      }),
    })
    const patchedStyle = frozenCfg?.validAttributes?.style as Record<string, unknown>
    expect(patchedStyle.padding).toBe(true)
    expect(patchedStyle[NUC_STYLE_CLASS_PROP]).toBe(true)
    expect(patchedStyle[NUC_STYLE_VARS_PROP]).toBe(true)
    expect(patchedStyle[NUC_STYLE_INLINE_FLAGS_PROP]).toBe(true)
    expect(patchedStyle[NUC_STYLE_INLINE_KEYS_PROP]).toBe(true)

    const { runtime, calls, events } = createMockRuntime()
    const { rpi } = createMockPrivateInterface(events)
    installRnLiteRuntime({ privateInterface: rpi, runtime })

    const wrapper = rpi.fabricUIManager!.createNode!(
      99,
      'RCTScrollContentView',
      1,
      {
        [NUC_STYLE_CLASS_PROP]: 'p-4 gap-2',
        [NUC_STYLE_VARS_PROP]: '--gap\x1e8px',
        [NUC_STYLE_INLINE_FLAGS_PROP]: NucInlineFlag.HasInlineStyle,
        [NUC_STYLE_INLINE_KEYS_PROP]: 'paddingBottom',
      },
      null,
    )

    expect(calls.length).toBe(1)
    expect(calls[0]).toMatchObject({
      tag: 99,
      surfaceId: 1,
      shadowNodeWrapper: wrapper,
      className: 'p-4 gap-2',
      inlineVarsEncoded: '--gap\x1e8px',
      inlineFlags: NucInlineFlag.HasInlineStyle,
      inlineStyleKeys: 'paddingBottom',
    })

    // Clearing __nucStyleClassName to null on update sends "" so C++ resets styles cleanly.
    rpi.fabricUIManager!.cloneNodeWithNewProps!(wrapper, {
      [NUC_STYLE_CLASS_PROP]: null,
      [NUC_STYLE_INLINE_KEYS_PROP]: null,
    })
    expect(calls.length).toBe(2)
    expect(calls[1]).toMatchObject({
      className: '',
      inlineStyleKeys: '',
      inlineFlags: -1,
    })
  })

  test('RN 0.86 fallback wraps globalThis.nativeFabricUIManager via self-restoring Proxy when rpi.fabricUIManager is absent', () => {
    const { runtime, calls, events } = createMockRuntime()
    const { rpi } = createMockPrivateInterface(events)
    let registeredHandler: unknown = null
    const origGlobalFabric = {
      ...rpi.fabricUIManager!,
      registerEventHandler(handler: unknown) {
        events.push('origRegisterEventHandler')
        registeredHandler = handler
      },
    }
    ;(globalThis as { nativeFabricUIManager?: unknown }).nativeFabricUIManager = origGlobalFabric

    const rn086PrivateInterface: RnPrivateInterface = {
      ReactNativeViewConfigRegistry: rpi.ReactNativeViewConfigRegistry,
      fabricUIManager: undefined,
    }
    expect(installRnLiteRuntime({ privateInterface: rn086PrivateInterface, runtime })).toBe(true)

    // Simulate ReactFabric module init destructuring global nativeFabricUIManager.
    const hooked = (globalThis as { nativeFabricUIManager?: typeof origGlobalFabric })
      .nativeFabricUIManager!
    expect(hooked).not.toBe(origGlobalFabric)
    const { createNode, cloneNodeWithNewProps, registerEventHandler } = hooked
    const fakeDispatch = () => {}
    registerEventHandler(fakeDispatch)

    // Immediately restored to untouched original HostObject for UIManagerBinding::getBinding().
    expect((globalThis as { nativeFabricUIManager?: unknown }).nativeFabricUIManager).toBe(
      origGlobalFabric,
    )
    expect(registeredHandler).toBe(fakeDispatch)

    // Destructured Fabric methods remain wrapped and dispatch metadata cleanly.
    const wrapper = createNode!(11, 'RCTView', 1, { className: 'bg-primary' }, null)
    expect(calls.length).toBe(1)
    expect(calls[0]).toMatchObject({ tag: 11, surfaceId: 1, className: 'bg-primary' })
    cloneNodeWithNewProps!(wrapper, { className: 'bg-gray' })
    expect(calls.length).toBe(2)
    expect(calls[1]).toMatchObject({ className: 'bg-gray' })
  })

  test('classifies pristine createNode payloads for mount Props dedup without false positives', () => {
    const { runtime, calls, events } = createMockRuntime()
    const { rpi } = createMockPrivateInterface(events)
    installRnLiteRuntime({ privateInterface: rpi, runtime })

    // 1. Pure nucss-only View payload -> PristinePureHostProps.
    const w1 = rpi.fabricUIManager!.createNode!(1, 'RCTView', 1, { className: 'p-2 bg-primary' }, null)
    expect(calls[0]!.inlineFlags).toBe(NucInlineFlag.PristinePureHostProps)

    // 2. RN default <Text> payloads (iOS accessible=true, Android accessible=false, overflow=hidden)
    // produce distinct non-zero PristineDefaultTextProps signatures.
    rpi.fabricUIManager!.createNode!(
      2,
      'RCTText',
      1,
      {
        className: 'text-sm text-foreground',
        accessible: true,
        allowFontScaling: true,
        ellipsizeMode: 'tail',
        overflow: 'hidden',
      },
      null,
    )
    expect(calls[1]!.inlineFlags & NucInlineFlag.PristineDefaultTextProps).not.toBe(0)

    rpi.fabricUIManager!.createNode!(
      20,
      'RCTText',
      1,
      {
        className: 'text-sm text-foreground',
        accessible: false,
        allowFontScaling: true,
        ellipsizeMode: 'tail',
      },
      null,
    )
    expect(calls[2]!.inlineFlags & NucInlineFlag.PristineDefaultTextProps).not.toBe(0)
    expect(calls[2]!.inlineFlags).not.toBe(calls[1]!.inlineFlags)

    // 3. Extra host prop (testID / nativeID / numberOfLines) -> NOT pristine (0).
    rpi.fabricUIManager!.createNode!(3, 'RCTView', 1, { className: 'p-2', testID: 'card-1' }, null)
    expect(calls[3]!.inlineFlags).toBe(0)

    // 4. Non-default <Text> prop value (allowFontScaling: false) -> NOT pristine (0).
    rpi.fabricUIManager!.createNode!(
      4,
      'RCTText',
      1,
      {
        className: 'text-sm',
        accessible: true,
        allowFontScaling: false,
        disabled: false,
        ellipsizeMode: 'tail',
      },
      null,
    )
    expect(calls[4]!.inlineFlags).toBe(0)

    // 5. Partial update (cloneNodeWithNewProps) never sets pristine bits.
    rpi.fabricUIManager!.cloneNodeWithNewProps!(w1, { className: 'p-4' })
    expect(calls[5]!.inlineFlags).toBe(-1)
  })
})

describe('elements the JSX runtime did not see (code compiled with another JSX runtime)', () => {
  test('their inline style keys come from the Fabric props, so the stylesheet does not replace them', () => {
    const { runtime, calls } = createMockRuntime()
    const { rpi } = createMockPrivateInterface([])
    installRnLiteRuntime({ privateInterface: rpi, runtime })
    const fabric = rpi.fabricUIManager!

    // React flattens `style` into the props it hands Fabric.
    const created = fabric.createNode!(
      7,
      'RCTView',
      1,
      { position: 'absolute', borderWidth: 4, borderColor: 0xff0000ff, padding: 8, testID: 'x', margin: undefined },
      null,
    )
    expect(calls).toHaveLength(1)
    expect(calls[0]).toMatchObject({
      tag: 7,
      surfaceId: 1,
      shadowNodeWrapper: created,
      className: null,
      inlineFlags: NucInlineFlag.HasInlineStyle | NucInlineFlag.DerivedInlineKeys,
      inlineStyleKeys: 'position,borderWidth,borderColor,padding',
    })

    // An update sends a change to the keys; native applies it to derived keys only.
    const cloned = fabric.cloneNodeWithNewProps!(created, { borderWidth: null, margin: 2, testID: 'y' })
    expect(calls[1]).toMatchObject({
      shadowNodeWrapper: cloned,
      className: null,
      inlineFlags: -1,
      inlineStyleKeys: `${NUC_INLINE_KEYS_DELTA_PREFIX}-borderWidth,+margin`,
    })

    // Props that hold no style, and React Native's default component props, send nothing.
    fabric.createNode!(8, 'RCTText', 1, { accessible: true, ellipsizeMode: 'tail', numberOfLines: 0 }, null)
    fabric.cloneNodeWithNewProps!(cloned, { testID: 'z' })
    expect(calls).toHaveLength(2)

    // Updating the value of an already-tracked derived key skips a redundant JSI call.
    const sameKey = fabric.cloneNodeWithNewProps!(cloned, { padding: 16 })
    expect(calls).toHaveLength(2)
    // Removing a key that was never set also skips a redundant JSI call.
    const noChange = fabric.cloneNodeWithNewProps!(sameKey, { opacity: null })
    expect(calls).toHaveLength(2)
    // Adding a genuinely new key sends only that key.
    fabric.cloneNodeWithNewProps!(noChange, { opacity: 0.5 })
    expect(calls).toHaveLength(3)
    expect(calls[2]).toMatchObject({
      inlineFlags: -1,
      inlineStyleKeys: `${NUC_INLINE_KEYS_DELTA_PREFIX}+opacity`,
    })
  })

  test('forwarded className on a precompiled host still derives its inline style keys', () => {
    const { runtime, calls } = createMockRuntime()
    const { rpi } = createMockPrivateInterface([])
    installRnLiteRuntime({ privateInterface: rpi, runtime })
    const fabric = rpi.fabricUIManager!

    const created = fabric.createNode!(
      9,
      'RCTView',
      1,
      { className: 'p-4', backgroundColor: 0xffffffff, borderRadius: 12 },
      null,
    )
    expect(calls).toHaveLength(1)
    expect(calls[0]).toMatchObject({
      tag: 9,
      className: 'p-4',
      inlineFlags: NucInlineFlag.HasInlineStyle | NucInlineFlag.DerivedInlineKeys,
      inlineStyleKeys: 'backgroundColor,borderRadius',
    })

    // Updating both className and inline style sends both in one call.
    fabric.cloneNodeWithNewProps!(created, { className: 'p-6', padding: 4 })
    expect(calls).toHaveLength(2)
    expect(calls[1]).toMatchObject({
      className: 'p-6',
      inlineFlags: -1,
      inlineStyleKeys: `${NUC_INLINE_KEYS_DELTA_PREFIX}+padding`,
    })
  })

  test('react-native-svg root views (bbWidth/bbHeight) do not derive presentational hints as inline styles', () => {
    const { runtime, calls } = createMockRuntime()
    const { rpi } = createMockPrivateInterface([])
    installRnLiteRuntime({ privateInterface: rpi, runtime })
    const fabric = rpi.fabricUIManager!

    const svg = fabric.createNode!(
      10,
      'RNSVGSvgView',
      1,
      { bbWidth: 24, bbHeight: 24, width: 24, height: 24, backgroundColor: 'transparent', borderWidth: 0, flex: 0 },
      null,
    )
    fabric.cloneNodeWithNewProps!(svg, { bbWidth: 32, width: 32 })
    expect(calls).toHaveLength(0)
  })

  test('the style keys and component props are the keys native maps to CSS properties', () => {
    const source = readFileSync(join(import.meta.dir, '../cpp/NucRnRegistry.cpp'), 'utf8')
    const body = source.slice(source.indexOf('void mapInlineKeyToMask('), source.indexOf('\n}\n', source.indexOf('void mapInlineKeyToMask(')))
    const nativeKeys = [...body.matchAll(/key == "([A-Za-z]+)"/g)].map((m) => m[1]!)
    expect(nativeKeys.length).toBeGreaterThan(100)
    expect([...INLINE_STYLE_PROP_KEYS, ...INLINE_COMPONENT_PROP_KEYS].sort()).toEqual([...new Set(nativeKeys)].sort())
  })
})

describe('runtime.ts hot-path optimizations', () => {
  test('RCTRawText bypasses payload scanning and setNodeMeta on create and handles subsequent text updates cleanly', () => {
    const { runtime, calls, events } = createMockRuntime()
    const { rpi } = createMockPrivateInterface(events)
    installRnLiteRuntime({ privateInterface: rpi, runtime })

    let ownKeysCalls = 0
    const rawTextProps = new Proxy(
      { text: 'hello' },
      {
        ownKeys(t) {
          ownKeysCalls += 1
          return Reflect.ownKeys(t)
        },
      },
    )
    const wrapper = rpi.fabricUIManager!.createNode!(101, 'RCTRawText', 1, rawTextProps, null)
    expect(ownKeysCalls).toBe(0)
    expect(calls).toHaveLength(0)

    // Subsequent text updates on the raw text node emit zero metadata calls.
    rpi.fabricUIManager!.cloneNodeWithNewProps!(wrapper, { text: 'world' })
    expect(calls).toHaveLength(0)
  })

  test('caches patched viewConfigs per component name and invalidates cache on ViewConfigRegistry.register', () => {
    const { runtime, events } = createMockRuntime()
    const { rpi } = createMockPrivateInterface(events)
    let origGetCalls = 0
    const origGet = rpi.ReactNativeViewConfigRegistry!.get!
    rpi.ReactNativeViewConfigRegistry!.get = function (name: string) {
      origGetCalls += 1
      return origGet.call(this, name)
    }

    installRnLiteRuntime({ privateInterface: rpi, runtime })

    const cfg1 = rpi.ReactNativeViewConfigRegistry!.get!('RCTView')
    const cfg2 = rpi.ReactNativeViewConfigRegistry!.get!('RCTView')
    expect(cfg1).toBe(cfg2)
    expect(origGetCalls).toBe(1)
    expect(cfg1?.validAttributes?.className).toBe(true)

    // Fast Refresh re-registration invalidates the cached entry and patches the new config.
    rpi.ReactNativeViewConfigRegistry!.register!('RCTView', () => ({
      validAttributes: { nativeID: true, customFreshProp: true },
    }))
    const cfg3 = rpi.ReactNativeViewConfigRegistry!.get!('RCTView')
    expect(cfg3).not.toBe(cfg1)
    expect(cfg3?.validAttributes?.customFreshProp).toBe(true)
    expect(cfg3?.validAttributes?.className).toBe(true)
  })

  test('shared EMPTY_KEY_SET is never mutated when a clean node later receives derived inline style updates', () => {
    const { runtime, calls, events } = createMockRuntime()
    const { rpi } = createMockPrivateInterface(events)
    installRnLiteRuntime({ privateInterface: rpi, runtime })
    const fabric = rpi.fabricUIManager!

    const w1 = fabric.createNode!(201, 'RCTView', 1, {}, null)
    const w2 = fabric.createNode!(202, 'RCTView', 1, { testID: 'plain-2' }, null)
    expect(calls).toHaveLength(0)

    // Adding an inline style to w1 must not leak into w2's tracked key set.
    fabric.cloneNodeWithNewProps!(w1, { opacity: 0.5 })
    expect(calls).toHaveLength(1)
    expect(calls[0]!.inlineStyleKeys).toBe(`${NUC_INLINE_KEYS_DELTA_PREFIX}+opacity`)

    // Adding the same key to w2 still emits `+opacity` (proving EMPTY_KEY_SET stayed empty).
    fabric.cloneNodeWithNewProps!(w2, { opacity: 0.25 })
    expect(calls).toHaveLength(2)
    expect(calls[1]!.inlineStyleKeys).toBe(`${NUC_INLINE_KEYS_DELTA_PREFIX}+opacity`)
  })

  test('single-pass createNode scan preserves pristine <Text> overflow exclusion and complex __nuc* payloads', () => {
    const { runtime, calls, events } = createMockRuntime()
    const { rpi } = createMockPrivateInterface(events)
    installRnLiteRuntime({ privateInterface: rpi, runtime })
    const fabric = rpi.fabricUIManager!

    // Pristine RN default <Text> with `overflow: 'hidden'` must NOT derive `overflow` as inline style.
    fabric.createNode!(
      301,
      'RCTText',
      1,
      { className: 'text-base', accessible: true, allowFontScaling: true, ellipsizeMode: 'tail', overflow: 'hidden' },
      null,
    )
    expect(calls[0]!.inlineStyleKeys).toBeNull()
    expect(calls[0]!.inlineFlags & NucInlineFlag.PristineDefaultTextProps).not.toBe(0)
    expect(calls[0]!.inlineFlags & NucInlineFlag.DerivedInlineKeys).toBe(0)

    // Complex payload with `__nucAttrs` and `style`-derived inline prop without explicit `__nucInlineKeys`.
    fabric.createNode!(
      302,
      'RCTView',
      1,
      { className: 'card', [NUC_ATTRS_PROP]: 'data-open\x1etrue', backgroundColor: 0xff0000ff },
      null,
    )
    expect(calls[1]).toMatchObject({
      className: 'card',
      attrsEncoded: 'data-open\x1etrue',
      inlineStyleKeys: 'backgroundColor',
      inlineFlags: NucInlineFlag.HasInlineStyle | NucInlineFlag.DerivedInlineKeys,
    })
  })

  test('stripNucPropsOnCreate forwards null for pure-nucss payloads and strips className/__nuc* from mixed payloads while preserving full setNodeMeta', () => {
    const forwarded: Array<Record<string, unknown> | null> = []
    const { runtime, calls, events } = createMockRuntime()
    const { rpi } = createMockPrivateInterface(events)
    const origCreate = rpi.fabricUIManager!.createNode!
    rpi.fabricUIManager!.createNode = function (tag, viewName, surfaceId, props, handle) {
      forwarded.push(props)
      return origCreate.call(this, tag, viewName, surfaceId, props, handle)
    }

    installRnLiteRuntime({ privateInterface: rpi, runtime, stripNucPropsOnCreate: true })
    const fabric = rpi.fabricUIManager!

    // 1. Pure className -> null forwarded to Fabric (hits defaultSharedProps), full meta dispatched.
    fabric.createNode!(401, 'NucCssView', 1, { className: 'p-4 bg-primary' }, null)
    expect(forwarded[0]).toBeNull()
    expect(calls[0]).toMatchObject({
      tag: 401,
      className: 'p-4 bg-primary',
      inlineFlags: NucInlineFlag.PristinePureHostProps,
      inlineStyleKeys: null,
    })

    // 2. Pure className + __nucAttrs + __nucVars -> null forwarded, all metadata intact.
    fabric.createNode!(
      402,
      'NucCssView',
      1,
      { className: 'card', [NUC_ATTRS_PROP]: 'data-open\x1etrue', [NUC_VARS_PROP]: '--a\x1e1' },
      null,
    )
    expect(forwarded[1]).toBeNull()
    expect(calls[1]).toMatchObject({
      tag: 402,
      className: 'card',
      attrsEncoded: 'data-open\x1etrue',
      inlineVarsEncoded: '--a\x1e1',
      inlineFlags: NucInlineFlag.PristinePureHostProps,
    })

    // 3. Mixed payload -> only real RN props forwarded; className and __nuc* stripped.
    fabric.createNode!(
      403,
      'NucCssView',
      1,
      {
        className: 'card',
        testID: 'c1',
        opacity: 0.5,
        [NUC_INLINE_KEYS_PROP]: 'opacity',
        [NUC_INLINE_FLAGS_PROP]: NucInlineFlag.HasInlineStyle,
      },
      null,
    )
    expect(forwarded[2]).toEqual({ testID: 'c1', opacity: 0.5 })
    expect(calls[2]).toMatchObject({
      tag: 403,
      className: 'card',
      inlineFlags: NucInlineFlag.HasInlineStyle,
      inlineStyleKeys: 'opacity',
    })

    // 4. Composite __nucStyle* carrier + real style prop -> carrier keys stripped, style prop kept.
    fabric.createNode!(
      404,
      'RCTScrollContentView',
      1,
      { [NUC_STYLE_CLASS_PROP]: 'p-4', paddingBottom: 12 },
      null,
    )
    expect(forwarded[3]).toEqual({ paddingBottom: 12 })
    expect(calls[3]).toMatchObject({
      tag: 404,
      className: 'p-4',
      inlineFlags: NucInlineFlag.HasInlineStyle | NucInlineFlag.DerivedInlineKeys,
      inlineStyleKeys: 'paddingBottom',
    })

    // 5. Plain payload without nucss keys -> passed through unchanged (same object reference).
    const plain = { testID: 'plain-405' }
    fabric.createNode!(405, 'RCTView', 1, plain, null)
    expect(forwarded[4]).toBe(plain)
  })

  test('restoreGlobalFabric retries until globalThis.nativeFabricUIManager points to fabricProxy', () => {
    const g = globalThis as Record<string, unknown>
    const prevFabric = g.nativeFabricUIManager
    try {
      const rawFabric = {
        createNode: (..._args: unknown[]) => ({ id: 'node' }),
        cloneNodeWithNewProps: (..._args: unknown[]) => ({ id: 'cloned' }),
        cloneNodeWithNewChildrenAndProps: (..._args: unknown[]) => ({ id: 'cloned-children' }),
        registerEventHandler: (..._args: unknown[]) => undefined,
      }
      g.nativeFabricUIManager = rawFabric

      const { runtime } = createMockRuntime()
      const registry = {
        get: () => ({ validAttributes: {} }),
        register: (_name: string, cb: () => Record<string, unknown>) => cb(),
      }
      installRnLiteRuntime({
        runtime,
        privateInterface: { ReactNativeViewConfigRegistry: registry },
      })

      const fabricProxy = g.nativeFabricUIManager as typeof rawFabric
      expect(fabricProxy).not.toBe(rawFabric)

      // Another instrumentation layer temporarily wraps globalThis.nativeFabricUIManager.
      const outerWrapper = { wrapped: fabricProxy }
      g.nativeFabricUIManager = outerWrapper

      // First call while outerWrapper is installed must NOT abandon restoration.
      fabricProxy.registerEventHandler()
      expect(g.nativeFabricUIManager).toBe(outerWrapper)

      // Once the outer wrapper restores fabricProxy onto globalThis, the next call restores rawFabric.
      g.nativeFabricUIManager = fabricProxy
      fabricProxy.createNode(501, 'RCTView', 1, { className: 'box' }, null)
      expect(g.nativeFabricUIManager).toBe(rawFabric)
    } finally {
      if (prevFabric === undefined) {
        delete g.nativeFabricUIManager
      } else {
        g.nativeFabricUIManager = prevFabric
      }
    }
  })
})

interface BatchCallRecord {
  expectedBaseClassId: number
  newClasses: readonly string[] | null
  baseRevision: number
  count: number
  items: Array<{
    tag: number
    surfaceId: number
    revision: number
    wrapper: unknown
    classId: number
    className: string | null
    inlineFlags: number
  }>
}

function createBatchMockRuntime(options?: {
  rejectAll?: boolean
  throwOnBatch?: boolean
  throwOnSetMeta?: boolean
  prefillNativeClasses?: readonly string[]
}): {
  runtime: NucRnRuntime
  directCalls: MetaCall[]
  batchCalls: BatchCallRecord[]
  capturedWrapperArrays: Array<readonly unknown[]>
  events: string[]
  nativeClassTable: string[]
  simulateNativeSessionReset: () => void
} {
  const directCalls: MetaCall[] = []
  const batchCalls: BatchCallRecord[] = []
  const capturedWrapperArrays: Array<readonly unknown[]> = []
  const events: string[] = []
  const nativeClassTable: string[] = options?.prefillNativeClasses
    ? [...options.prefillNativeClasses]
    : []

  const runtime: NucRnRuntime = {
    abiVersion: NUC_RN_JSI_ABI_VERSION,
    registerStyles: () => true,
    setNodeMeta: (
      tag,
      surfaceId,
      revision,
      shadowNodeWrapper,
      className,
      attrsEncoded,
      inlineVarsEncoded,
      inlineFlags,
      inlineStyleKeys,
    ) => {
      events.push('setNodeMeta')
      if (options?.throwOnSetMeta) {
        throw new Error('simulated setNodeMeta failure')
      }
      directCalls.push({
        tag,
        surfaceId,
        revision,
        shadowNodeWrapper,
        className,
        attrsEncoded,
        inlineVarsEncoded,
        inlineFlags,
        inlineStyleKeys,
      })
    },
    setNodeMetaBatch: (
      expectedBaseClassId,
      newClasses,
      baseRevision,
      count,
      wrappers,
      packedInts,
    ) => {
      events.push('setNodeMetaBatch')
      capturedWrapperArrays.push(wrappers)
      if (options?.throwOnBatch) {
        throw new Error('simulated setNodeMetaBatch failure')
      }
      if (options?.rejectAll) {
        return false
      }
      if (expectedBaseClassId === -1) {
        nativeClassTable.length = 0
      } else if (expectedBaseClassId !== nativeClassTable.length) {
        return false
      }
      if (newClasses) {
        for (const cls of newClasses) {
          nativeClassTable.push(cls)
        }
      }
      const items: BatchCallRecord['items'] = []
      for (let i = 0; i < count; i += 1) {
        const off = i * 4
        const classId = packedInts[off + 2]!
        items.push({
          tag: packedInts[off]!,
          surfaceId: packedInts[off + 1]!,
          revision: baseRevision + i,
          wrapper: wrappers[i],
          classId,
          className: classId > 0 ? (nativeClassTable[classId - 1] ?? null) : null,
          inlineFlags: packedInts[off + 3]!,
        })
      }
      batchCalls.push({
        expectedBaseClassId,
        newClasses: newClasses ? [...newClasses] : null,
        baseRevision,
        count,
        items,
      })
      return true
    },
    setRootAttr: () => {
      events.push('setRootAttr')
    },
    setRootClasses: () => {
      events.push('setRootClasses')
    },
    setRootVar: () => {
      events.push('setRootVar')
      return true
    },
    getVar: (_name, target) => {
      events.push(target !== undefined ? 'getVar:node' : 'getVar:root')
      return 'val'
    },
    isDark: () => {
      events.push('isDark')
      return false
    },
    inspectNode: () => {
      events.push('inspectNode')
      return null
    },
    resetMotion: () => {
      events.push('resetMotion')
      return true
    },
    setNodeMotionEvents: (tag, surfaceId) => {
      events.push('setNodeMotionEvents')
      return { surfaceId, tag }
    },
    setEnvironment: () => {},
    setSafeAreaInsets: () => {},
    getMetrics: () => {
      events.push('getMetrics')
      return {
        abiVersion: NUC_RN_JSI_ABI_VERSION,
        ruleCount: 0,
        surfaceCount: 0,
        nodeCount: 0,
        metaCount: directCalls.length + batchCalls.reduce((acc, b) => acc + b.count, 0),
        lastCommits: [],
      }
    },
  }

  return {
    runtime,
    directCalls,
    batchCalls,
    capturedWrapperArrays,
    events,
    nativeClassTable,
    simulateNativeSessionReset: () => {
      nativeClassTable.length = 0
    },
  }
}

function createBatchPrivateInterface(events: string[]): RnPrivateInterface {
  const { rpi } = createMockPrivateInterface(events)
  rpi.fabricUIManager!.completeRoot = () => {
    events.push('origCompleteRoot')
  }
  return rpi
}

describe('setNodeMetaBatch + classId batching and safety-flush', () => {
  test('RN 0.87+: batches pure createNode calls into one setNodeMetaBatch right before completeRoot and deduplicates classes across renders', () => {
    const { runtime, directCalls, batchCalls, events } = createBatchMockRuntime()
    const rpi = createBatchPrivateInterface(events)
    installRnLiteRuntime({ privateInterface: rpi, runtime })
    const fabric = rpi.fabricUIManager!

    const w1 = fabric.createNode!(10, 'NucCssView', 1, { className: 'p-4 bg-card' }, null)
    const w2 = fabric.createNode!(12, 'RCTText', 1, { className: 'text-sm', accessible: true, allowFontScaling: true, ellipsizeMode: 'tail' }, null)
    const w3 = fabric.createNode!(14, 'NucCssView', 1, { className: 'p-4 bg-card' }, null)
    const w4 = fabric.createNode!(16, 'NucCssView', 1, { className: '' }, null)

    // Queued until completeRoot: zero JSI meta calls so far.
    expect(directCalls).toHaveLength(0)
    expect(batchCalls).toHaveLength(0)

    fabric.completeRoot!(1, [])
    expect(directCalls).toHaveLength(0)
    expect(batchCalls).toHaveLength(1)
    expect(events).toEqual([
      'origCreateNode',
      'origCreateNode',
      'origCreateNode',
      'origCreateNode',
      'setNodeMetaBatch',
      'origCompleteRoot',
    ])

    const b0 = batchCalls[0]!
    expect(b0.expectedBaseClassId).toBe(0)
    expect(b0.newClasses).toEqual(['p-4 bg-card', 'text-sm'])
    expect(b0.count).toBe(4)
    expect(b0.items[0]).toMatchObject({
      tag: 10,
      surfaceId: 1,
      wrapper: w1,
      classId: 1,
      className: 'p-4 bg-card',
      inlineFlags: NucInlineFlag.PristinePureHostProps,
    })
    expect(b0.items[1]).toMatchObject({
      tag: 12,
      wrapper: w2,
      classId: 2,
      className: 'text-sm',
    })
    expect(b0.items[1]!.inlineFlags & NucInlineFlag.PristineDefaultTextProps).not.toBe(0)
    expect(b0.items[2]).toMatchObject({
      tag: 14,
      wrapper: w3,
      classId: 1,
      className: 'p-4 bg-card',
    })
    expect(b0.items[3]).toMatchObject({
      tag: 16,
      wrapper: w4,
      classId: 0,
      className: null,
    })
    expect(b0.items[3]!.revision).toBe(b0.items[0]!.revision + 3)

    // Second render using already-interned classes sends `newClasses = null` (zero JSI strings).
    fabric.createNode!(20, 'NucCssView', 1, { className: 'p-4 bg-card' }, null)
    fabric.completeRoot!(1, [])
    expect(batchCalls).toHaveLength(2)
    expect(batchCalls[1]!.expectedBaseClassId).toBe(2)
    expect(batchCalls[1]!.newClasses).toBeNull()
    expect(batchCalls[1]!.items[0]!.classId).toBe(1)
    expect(batchCalls[1]!.items[0]!.className).toBe('p-4 bg-card')
  })

  test('RN 0.86 Proxy: wraps destructured completeRoot and restores globalThis.nativeFabricUIManager cleanly', () => {
    const { runtime, batchCalls, events } = createBatchMockRuntime()
    const rpi = createBatchPrivateInterface(events)
    const origGlobalFabric = {
      ...rpi.fabricUIManager!,
      registerEventHandler() {
        events.push('origRegisterEventHandler')
      },
    }
    ;(globalThis as { nativeFabricUIManager?: unknown }).nativeFabricUIManager = origGlobalFabric

    const rn086Rpi: RnPrivateInterface = {
      ReactNativeViewConfigRegistry: rpi.ReactNativeViewConfigRegistry,
      fabricUIManager: undefined,
    }
    expect(installRnLiteRuntime({ privateInterface: rn086Rpi, runtime })).toBe(true)

    const hooked = (globalThis as { nativeFabricUIManager?: typeof origGlobalFabric })
      .nativeFabricUIManager!
    const { createNode, completeRoot, registerEventHandler } = hooked
    registerEventHandler()
    expect((globalThis as { nativeFabricUIManager?: unknown }).nativeFabricUIManager).toBe(
      origGlobalFabric,
    )

    events.length = 0
    createNode!(100, 'NucCssView', 1, { className: 'flex-1' }, null)
    createNode!(102, 'NucCssView', 1, { className: 'flex-1' }, null)
    expect(batchCalls).toHaveLength(0)

    completeRoot!(1, [])
    expect(events).toEqual([
      'origCreateNode',
      'origCreateNode',
      'setNodeMetaBatch',
      'origCompleteRoot',
    ])
    expect(batchCalls).toHaveLength(1)
    expect(batchCalls[0]!.count).toBe(2)
    expect(batchCalls[0]!.newClasses).toEqual(['flex-1'])
  })

  test('self-heals classId dictionary after native resetForNewSession without losing a single node, and falls back to setNodeMeta if retry also fails', () => {
    const { runtime, directCalls, batchCalls, events, simulateNativeSessionReset } =
      createBatchMockRuntime()
    const rpi = createBatchPrivateInterface(events)
    installRnLiteRuntime({ privateInterface: rpi, runtime })
    const fabric = rpi.fabricUIManager!

    // Session 1: intern 3 classes.
    fabric.createNode!(1, 'NucCssView', 1, { className: 'a' }, null)
    fabric.createNode!(2, 'NucCssView', 1, { className: 'b' }, null)
    fabric.createNode!(3, 'NucCssView', 1, { className: 'c' }, null)
    fabric.completeRoot!(1, [])
    expect(batchCalls).toHaveLength(1)
    expect(batchCalls[0]!.newClasses).toEqual(['a', 'b', 'c'])

    // Simulate native `resetForNewSession()` clearing native class table while JS still holds 3 classes.
    simulateNativeSessionReset()

    // Session 2: mix of previously seen class 'b', brand-new class 'd', and empty class ''.
    fabric.createNode!(10, 'NucCssView', 1, { className: 'b' }, null)
    fabric.createNode!(11, 'NucCssView', 1, { className: 'd' }, null)
    fabric.createNode!(12, 'NucCssView', 1, { className: '' }, null)
    fabric.completeRoot!(1, [])

    // First attempt rejected (expectedBaseClassId=3 != 0); retry succeeded with replace sentinel -1 ['b', 'd'].
    expect(batchCalls).toHaveLength(2)
    expect(directCalls).toHaveLength(0)
    const healed = batchCalls[1]!
    expect(healed.expectedBaseClassId).toBe(-1)
    expect(healed.newClasses).toEqual(['b', 'd'])
    expect(healed.items.map((x) => [x.tag, x.classId, x.className])).toEqual([
      [10, 1, 'b'],
      [11, 2, 'd'],
      [12, 0, null],
    ])

    // Self-healing also recovers when the native table is NON-EMPTY with stale classes from another session.
    const staleNative = createBatchMockRuntime({
      prefillNativeClasses: ['stale-1', 'stale-2', 'stale-3', 'stale-4'],
    })
    const rpiStale = createBatchPrivateInterface(staleNative.events)
    installRnLiteRuntime({ privateInterface: rpiStale, runtime: staleNative.runtime })
    rpiStale.fabricUIManager!.createNode!(30, 'NucCssView', 1, { className: 'fresh-a' }, null)
    rpiStale.fabricUIManager!.createNode!(31, 'NucCssView', 1, { className: 'fresh-b' }, null)
    rpiStale.fabricUIManager!.completeRoot!(1, [])
    expect(staleNative.batchCalls).toHaveLength(1)
    expect(staleNative.batchCalls[0]!.expectedBaseClassId).toBe(-1)
    expect(staleNative.nativeClassTable).toEqual(['fresh-a', 'fresh-b'])
    // Subsequent flush succeeds on the very first attempt with expectedBaseClassId === 2 (zero mismatch loop).
    staleNative.events.length = 0
    rpiStale.fabricUIManager!.createNode!(32, 'NucCssView', 1, { className: 'fresh-a' }, null)
    rpiStale.fabricUIManager!.completeRoot!(1, [])
    expect(staleNative.events).toEqual(['origCreateNode', 'setNodeMetaBatch', 'origCompleteRoot'])
    expect(staleNative.batchCalls).toHaveLength(2)
    expect(staleNative.batchCalls[1]!.expectedBaseClassId).toBe(2)

    // If native rejects both attempts (e.g. broken mock), JS falls back cleanly to direct setNodeMeta.
    const failing = createBatchMockRuntime({ rejectAll: true })
    const rpiFail = createBatchPrivateInterface(failing.events)
    installRnLiteRuntime({ privateInterface: rpiFail, runtime: failing.runtime })
    rpiFail.fabricUIManager!.createNode!(20, 'NucCssView', 1, { className: 'fallback-cls' }, null)
    rpiFail.fabricUIManager!.completeRoot!(1, [])
    expect(failing.batchCalls).toHaveLength(0)
    expect(failing.directCalls).toHaveLength(1)
    expect(failing.directCalls[0]).toMatchObject({ tag: 20, className: 'fallback-cls' })
  })

  test('exception in setNodeMetaBatch falls back to setNodeMeta and completeRoot always invokes origCompleteRoot', () => {
    const throwingBatch = createBatchMockRuntime({ throwOnBatch: true })
    const rpi1 = createBatchPrivateInterface(throwingBatch.events)
    installRnLiteRuntime({ privateInterface: rpi1, runtime: throwingBatch.runtime })
    rpi1.fabricUIManager!.createNode!(1, 'NucCssView', 1, { className: 'c1' }, null)
    rpi1.fabricUIManager!.createNode!(2, 'NucCssView', 1, { className: 'c2' }, null)
    rpi1.fabricUIManager!.completeRoot!(1, [])

    // Batch threw -> fell back to direct setNodeMeta for both nodes AND still completed the root.
    expect(throwingBatch.directCalls).toHaveLength(2)
    expect(throwingBatch.directCalls.map((c) => [c.tag, c.className])).toEqual([
      [1, 'c1'],
      [2, 'c2'],
    ])
    expect(throwingBatch.events[throwingBatch.events.length - 1]).toBe('origCompleteRoot')

    // Even if BOTH setNodeMetaBatch and setNodeMeta throw, origCompleteRoot MUST still execute.
    const throwingAll = createBatchMockRuntime({ throwOnBatch: true, throwOnSetMeta: true })
    const rpi2 = createBatchPrivateInterface(throwingAll.events)
    installRnLiteRuntime({ privateInterface: rpi2, runtime: throwingAll.runtime })
    rpi2.fabricUIManager!.createNode!(3, 'NucCssView', 1, { className: 'c3' }, null)
    expect(() => rpi2.fabricUIManager!.completeRoot!(1, [])).not.toThrow()
    expect(throwingAll.events).toContain('origCompleteRoot')
  })

  test('Concurrent React yield / aborted render flushes via microtask without retaining ShadowNodeWrapper references', async () => {
    const { runtime, batchCalls, capturedWrapperArrays, events } = createBatchMockRuntime()
    const rpi = createBatchPrivateInterface(events)
    installRnLiteRuntime({ privateInterface: rpi, runtime })
    const fabric = rpi.fabricUIManager!

    fabric.createNode!(50, 'NucCssView', 1, { className: 'yielded' }, null)
    fabric.createNode!(52, 'NucCssView', 1, { className: 'yielded' }, null)
    expect(batchCalls).toHaveLength(0)

    // Yield without calling completeRoot -> microtask safety-flush delivers batch to native
    // and clears batchWrappers so no strong ShadowNodeWrapper references are retained.
    await Promise.resolve()
    expect(batchCalls).toHaveLength(1)
    expect(batchCalls[0]!.count).toBe(2)
    expect(capturedWrapperArrays[0]).toHaveLength(0)

    // Normal synchronous completeRoot drains batch immediately; subsequent microtask is a no-op.
    fabric.createNode!(54, 'NucCssView', 1, { className: 'sync' }, null)
    fabric.completeRoot!(1, [])
    expect(batchCalls).toHaveLength(2)
    expect(capturedWrapperArrays[1]).toHaveLength(0)
    await Promise.resolve()
    expect(batchCalls).toHaveLength(2)
  })

  test('auto-flushes at buffer overflow threshold (>4096 nodes) and caps classId table (>8192 unique strings)', () => {
    const { runtime, directCalls, batchCalls, events } = createBatchMockRuntime()
    const rpi = createBatchPrivateInterface(events)
    installRnLiteRuntime({ privateInterface: rpi, runtime })
    const fabric = rpi.fabricUIManager!

    // 4,097 nodes -> auto-flush at 4,096 + remaining 1 on completeRoot.
    for (let i = 1; i <= 4097; i += 1) {
      fabric.createNode!(i, 'NucCssView', 1, { className: 'card' }, null)
    }
    expect(batchCalls).toHaveLength(1)
    expect(batchCalls[0]!.count).toBe(4096)
    fabric.completeRoot!(1, [])
    expect(batchCalls).toHaveLength(2)
    expect(batchCalls[1]!.count).toBe(1)
    expect(directCalls).toHaveLength(0)

    // Exceed 8,192 unique class names: the 8,193rd unique class goes through direct setNodeMeta.
    for (let i = 1; i <= 8192; i += 1) {
      fabric.createNode!(10000 + i, 'NucCssView', 1, { className: `u-${i}` }, null)
    }
    fabric.completeRoot!(1, [])
    expect(directCalls).toHaveLength(1)
    expect(directCalls[0]!.className).toBe('u-8192')
  })

  test('safety-flush runs before tree-reading/mutating JSI APIs without splitting batches on isDark or :root getVar', () => {
    const { runtime, batchCalls, events } = createBatchMockRuntime()
    ;(globalThis as { __nucRn?: NucRnRuntime }).__nucRn = runtime
    const rpi = createBatchPrivateInterface(events)
    installRnLiteRuntime({ privateInterface: rpi })
    const fabric = rpi.fabricUIManager!
    const wrappedRt = tryGetNativeRuntime()!

    // `:root` getVar and `isDark` do NOT flush pending batch during render.
    fabric.createNode!(1, 'NucCssView', 1, { className: 'a' }, null)
    wrappedRt.isDark!()
    wrappedRt.getVar!('--brand')
    expect(batchCalls).toHaveLength(0)

    // Element-scoped `getVar(name, target)` flushes BEFORE calling native getVar.
    events.length = 0
    wrappedRt.getVar!('--brand', 1)
    expect(events).toEqual(['setNodeMetaBatch', 'getVar:node'])
    expect(batchCalls).toHaveLength(1)

    // `inspectNode`, `getMetrics`, `resetMotion`, `setNodeMotionEvents`, `setRootClasses`,
    // `setRootVar`, and `setRootAttr` all flush first.
    const checks: Array<[string, () => void]> = [
      ['inspectNode', () => wrappedRt.inspectNode!(2)],
      ['getMetrics', () => wrappedRt.getMetrics()],
      ['resetMotion', () => wrappedRt.resetMotion!(2)],
      ['setNodeMotionEvents', () => wrappedRt.setNodeMotionEvents!(2, 1, null, 1)],
      ['setRootClasses', () => wrappedRt.setRootClasses!('dark')],
      ['setRootVar', () => wrappedRt.setRootVar!('--x', '1')],
      ['setRootAttr', () => wrappedRt.setRootAttr('data-theme', 'dark')],
    ]
    let tag = 2
    for (const [expectedEvent, fn] of checks) {
      fabric.createNode!(tag++, 'NucCssView', 1, { className: 'a' }, null)
      events.length = 0
      fn()
      expect(events).toEqual(['setNodeMetaBatch', expectedEvent])
    }
  })

  test('tryGetNativeRuntime caches HostObject lookup for batch and non-batch runtimes and returns stable cached method wrappers', () => {
    // Simulate a JSI HostObject that returns a brand-new function object on every property read.
    const { runtime: baseBatch } = createBatchMockRuntime()
    const batchGets = new Map<string | symbol, number>()
    const hostObjectBatch = new Proxy(baseBatch, {
      get(target, prop, receiver) {
        batchGets.set(prop, (batchGets.get(prop) ?? 0) + 1)
        const val = Reflect.get(target, prop, receiver)
        if (typeof val === 'function') {
          return (...args: unknown[]) => (val as (...a: unknown[]) => unknown).apply(target, args)
        }
        return val
      },
    })
    ;(globalThis as { __nucRn?: NucRnRuntime }).__nucRn = hostObjectBatch

    const rt1 = tryGetNativeRuntime()!
    const rt2 = tryGetNativeRuntime()!
    const rt3 = tryGetNativeRuntime()!
    expect(rt1).toBe(rt2)
    expect(rt2).toBe(rt3)
    // `setNodeMetaBatch` was probed exactly once across all tryGetNativeRuntime() calls.
    expect(batchGets.get('setNodeMetaBatch')).toBe(1)

    // Method wrappers are cached by property name (stable identity, zero extra HostObject::get on read).
    const getVar1 = rt1.getVar
    const getVar2 = rt1.getVar
    const setRootClasses1 = rt1.setRootClasses
    const setRootClasses2 = rt1.setRootClasses
    expect(getVar1).toBe(getVar2)
    expect(setRootClasses1).toBe(setRootClasses2)
    expect(batchGets.get('getVar')).toBe(1)
    expect(batchGets.get('setRootClasses')).toBe(1)

    // Invoking the cached wrapper still delegates cleanly to the underlying HostObject.
    expect(getVar1!('--x')).toBe('val')
    setRootClasses1!('dark')

    // Non-batch HostObject is also cached so `setNodeMetaBatch` is probed only once.
    const { runtime: baseNonBatch } = createMockRuntime()
    const nonBatchGets = new Map<string | symbol, number>()
    const hostObjectNonBatch = new Proxy(baseNonBatch, {
      get(target, prop, receiver) {
        nonBatchGets.set(prop, (nonBatchGets.get(prop) ?? 0) + 1)
        return Reflect.get(target, prop, receiver)
      },
    })
    ;(globalThis as { __nucRn?: NucRnRuntime }).__nucRn = hostObjectNonBatch
    expect(tryGetNativeRuntime()).toBe(hostObjectNonBatch)
    expect(tryGetNativeRuntime()).toBe(hostObjectNonBatch)
    expect(tryGetNativeRuntime()).toBe(hostObjectNonBatch)
    expect(nonBatchGets.get('setNodeMetaBatch')).toBe(1)
  })

  test('pre-commit and post-commit cloneNodeWithNewProps preserve strict revision order and derived inline key deltas', () => {
    const { runtime, directCalls, batchCalls, events } = createBatchMockRuntime()
    const rpi = createBatchPrivateInterface(events)
    installRnLiteRuntime({ privateInterface: rpi, runtime })
    const fabric = rpi.fabricUIManager!

    // Pure createNode queued in batch -> pre-commit cloneNodeWithNewProps flushes batch first.
    const w1 = fabric.createNode!(70, 'NucCssView', 1, { className: 'btn', testID: 'b1' }, null)
    expect(batchCalls).toHaveLength(0)

    const w2 = fabric.cloneNodeWithNewProps!(w1, { className: 'btn active', opacity: 0.5 })
    expect(batchCalls).toHaveLength(1)
    expect(directCalls).toHaveLength(1)
    expect(events).toEqual([
      'origCreateNode',
      'origCloneNodeWithNewProps',
      'setNodeMetaBatch',
      'setNodeMeta',
    ])
    expect(directCalls[0]!.revision).toBeGreaterThan(batchCalls[0]!.items[0]!.revision)
    expect(directCalls[0]).toMatchObject({
      shadowNodeWrapper: w2,
      className: 'btn active',
      inlineFlags: -1,
      inlineStyleKeys: `${NUC_INLINE_KEYS_DELTA_PREFIX}+opacity`,
    })

    // Post-commit update removing opacity emits `~-opacity`.
    fabric.completeRoot!(1, [])
    fabric.cloneNodeWithNewProps!(w2, { opacity: null })
    expect(directCalls).toHaveLength(2)
    expect(directCalls[1]).toMatchObject({
      inlineFlags: -1,
      inlineStyleKeys: `${NUC_INLINE_KEYS_DELTA_PREFIX}-opacity`,
    })

    // Explicit flushPendingNodeMeta() helper drains queued items synchronously.
    fabric.createNode!(71, 'NucCssView', 1, { className: 'btn' }, null)
    expect(batchCalls).toHaveLength(1)
    flushPendingNodeMeta()
    expect(batchCalls).toHaveLength(2)
  })

  test('falls back to direct setNodeMeta when completeRoot or setNodeMetaBatch is absent', () => {
    // Case 1: runtime has setNodeMetaBatch, but fabricUIManager has no completeRoot.
    const m1 = createBatchMockRuntime()
    const { rpi: rpiNoComplete } = createMockPrivateInterface(m1.events)
    installRnLiteRuntime({ privateInterface: rpiNoComplete, runtime: m1.runtime })
    rpiNoComplete.fabricUIManager!.createNode!(1, 'NucCssView', 1, { className: 'a' }, null)
    expect(m1.batchCalls).toHaveLength(0)
    expect(m1.directCalls).toHaveLength(1)

    // Case 2: fabricUIManager has completeRoot, but runtime has no setNodeMetaBatch.
    const m2 = createMockRuntime()
    const rpiWithComplete = createBatchPrivateInterface(m2.events)
    installRnLiteRuntime({ privateInterface: rpiWithComplete, runtime: m2.runtime })
    rpiWithComplete.fabricUIManager!.createNode!(2, 'NucCssView', 1, { className: 'b' }, null)
    expect(m2.calls).toHaveLength(1)
    rpiWithComplete.fabricUIManager!.completeRoot!(1, [])
    expect(m2.calls).toHaveLength(1)
  })
})
