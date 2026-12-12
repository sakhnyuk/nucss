import { afterEach, describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  NUC_INLINE_KEYS_DELTA_PREFIX,
  NUC_RN_JSI_ABI_VERSION,
  NucInlineFlag,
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
  installRnLiteRuntime,
  patchViewConfig,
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
  delete (globalThis as { nativeFabricUIManager?: unknown }).nativeFabricUIManager
})

describe('B1 runtime installer (RN 0.82–0.89+ & Fast Refresh)', () => {
  test('resolves RN 0.88+ path first and falls back to RN 0.82–0.87 path with clear error if neither exists', () => {
    const tried88: string[] = []
    const mock88: RnPrivateInterface = { fabricUIManager: {} }
    const resolved88 = resolveRnPrivateInterface((id) => {
      tried88.push(id)
      if (id === RN_PRIVATE_INTERFACE_PATHS[0]) return mock88
      throw new Error('not found')
    })
    expect(resolved88).toBe(mock88)
    expect(tried88).toEqual(['react-native/react-private-interface'])

    const tried82: string[] = []
    const mock82: RnPrivateInterface = { fabricUIManager: {} }
    const resolved82 = resolveRnPrivateInterface((id) => {
      tried82.push(id)
      if (id === RN_PRIVATE_INTERFACE_PATHS[1]) return { default: mock82 }
      throw new Error('not found')
    })
    expect(resolved82).toBe(mock82)
    expect(tried82).toEqual([
      'react-native/react-private-interface',
      'react-native/Libraries/ReactPrivate/ReactNativePrivateInterface',
    ])

    expect(() =>
      resolveRnPrivateInterface(() => {
        throw new Error('module missing')
      }),
    ).toThrow(/React Native >=0\.82\.0/)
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

  test('RN 0.82-0.86 fallback wraps globalThis.nativeFabricUIManager via self-restoring Proxy when rpi.fabricUIManager is absent', () => {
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
