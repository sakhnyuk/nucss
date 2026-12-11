import { afterEach, describe, expect, test } from 'bun:test'
import type { EnvironmentHost } from '@nucss/rn-shared/native/environment'
import type { RnPrivateInterface } from '@nucss/rn-shared/native/privateInterface'
import { bootstrapRn, rendererLoadedBeforeBootstrap } from '../src/bootstrap.ts'

const g = globalThis as Record<string | symbol, unknown>

const savedR = g.__r

afterEach(() => {
  g.__r = savedR
})

describe('bootstrapRn', () => {
  test('wraps Fabric functions before reading react-native modules that could load ReactFabric', () => {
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

    delete g[Symbol.for('nucss.rn.bootstrapped')]
    delete g[Symbol.for('nucss.rnLite.environment')]

    const ok = bootstrapRn({
      privateInterface: {
        fabricUIManager,
        ReactNativeViewConfigRegistry: { get: () => undefined },
      } as unknown as RnPrivateInterface,
      environmentHost,
    })

    expect(ok).toBe(true)
    expect(fabricUIManager.createNode.name).toBe('wrappedCreateNode')
    expect(seenByRenderer).toBe('wrappedCreateNode')
    delete g[Symbol.for('nucss.rnLite.environment')]
  })

  test('detects ReactFabric initialized before bootstrap via Metro module registry', () => {
    g.__r = {
      getModules: () =>
        new Map([
          [0, { verboseName: 'node_modules/react-native/src/setup-env.js', isInitialized: true }],
          [
            1,
            {
              verboseName: 'node_modules/react-native/Libraries/Renderer/implementations/ReactFabric-dev.js',
              isInitialized: true,
            },
          ],
        ]),
    }
    expect(rendererLoadedBeforeBootstrap()).toBe(true)
  })
})
