import { afterEach, describe, expect, test } from 'bun:test'
import { bootstrapRnLite, rendererLoadedBeforeBootstrap } from '../src/bootstrap.ts'
import type { EnvironmentHost } from '@nucss/rn-shared/native/environment'
import type { RnPrivateInterface } from '@nucss/rn-shared/native/privateInterface'

const g = globalThis as Record<string | symbol, unknown>

describe('bootstrapRnLite', () => {
  test('wraps the Fabric functions before it reads react-native, whose modules can load the renderer', () => {
    // React Native's renderer takes `createNode` from the private interface when it loads, and `AccessibilityInfo`
    // loads it (RendererProxy): what the private interface holds when the bootstrap first uses react-native is what
    // React calls for every node. The environment host records it.
    const fabricUIManager = {
      createNode: function createNode() {},
      cloneNodeWithNewProps: function cloneNodeWithNewProps() {},
      cloneNodeWithNewChildrenAndProps: function cloneNodeWithNewChildrenAndProps() {},
    }
    let seenByRenderer: string | undefined
    const environmentHost = {
      AccessibilityInfo: {
        addEventListener() {
          seenByRenderer ??= fabricUIManager.createNode.name
          return { remove() {} }
        },
      },
    } as unknown as EnvironmentHost
    delete g[Symbol.for('nucss.rnLite.bootstrapped')]
    delete g[Symbol.for('nucss.rnLite.environment')]

    bootstrapRnLite({
      privateInterface: { fabricUIManager, ReactNativeViewConfigRegistry: { get: () => undefined } } as unknown as RnPrivateInterface,
      environmentHost,
    })

    expect(fabricUIManager.createNode.name).toBe('wrappedCreateNode')
    expect(seenByRenderer).toBe('wrappedCreateNode')
    delete g[Symbol.for('nucss.rnLite.environment')]
  })
})

const saved = g.__r

function metroWith(modules: Array<{ verboseName: string; isInitialized: boolean }>): void {
  const map = new Map(modules.map((mod, id) => [id, mod]))
  g.__r = { getModules: () => map }
}

afterEach(() => {
  g.__r = saved
})

describe('rendererLoadedBeforeBootstrap', () => {
  test('is true when Metro has initialized React Native\'s renderer', () => {
    // Expo: @expo/metro-runtime -> expo-asset -> Image -> RendererProxy -> ReactFabric.
    metroWith([
      { verboseName: 'node_modules/react-native/src/setup-env.js', isInitialized: true },
      { verboseName: 'node_modules/react-native/Libraries/Renderer/implementations/ReactFabric-dev.js', isInitialized: true },
    ])
    expect(rendererLoadedBeforeBootstrap()).toBe(true)
  })

  test('is false when the renderer is in the bundle but not loaded yet', () => {
    metroWith([
      { verboseName: 'node_modules/react-native/src/setup-env.js', isInitialized: true },
      { verboseName: 'node_modules/react-native/Libraries/Renderer/implementations/ReactFabric-dev.js', isInitialized: false },
    ])
    expect(rendererLoadedBeforeBootstrap()).toBe(false)
  })

  test('is false without Metro\'s module registry (a production bundle, Jest, Node)', () => {
    g.__r = undefined
    expect(rendererLoadedBeforeBootstrap()).toBe(false)
  })
})
