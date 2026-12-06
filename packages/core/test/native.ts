// A stand-in for the native runtime, for tests that load NitroUI's renderer or nucss's components outside an app.
// nitro-core reads `globalThis.NitroModulesProxy` once, when it is first imported: import this file before anything
// that imports NitroUI.

import { mock } from 'bun:test'
import { realpathSync } from 'node:fs'

type Recorded = [name: string, ...args: unknown[]]

/** What a test reads on a stand-in for a native object: the methods called and the properties set, in order. */
export type FakeNative = { layoutNodePtr: number; calls: Recorded[] } & Record<string, unknown>

let lastNode = 1000

/**
 * A native object's stand-in: every method does nothing and returns 0, every property keeps what was set. Both are
 * recorded in `calls` (a set property as `['set <name>', value]`).
 */
export function fakeNative(): FakeNative {
  const own: FakeNative = { layoutNodePtr: ++lastNode, calls: [] }
  return new Proxy(own, {
    get(target, key) {
      if (typeof key !== 'string' || key in target) return target[key as string]
      // Not a promise, for `await`.
      if (key === 'then') return undefined
      return (...args: unknown[]) => {
        target.calls.push([key, ...args])
        return 0
      }
    },
    set(target, key, value) {
      target.calls.push([`set ${String(key)}`, value])
      target[key as string] = value
      return true
    },
  })
}

/** The class every hybrid class name resolves to. */
class FakeHybrid {
  constructor() {
    return fakeNative()
  }
}

// NitroUI's package loads its runtime, which replaces the process's timers, console and microtask queue with the
// app's native ones: not in a test.
const renderer = realpathSync(new URL('../node_modules/nitro-ui-renderer/src/index.ts', import.meta.url).pathname)
mock.module(Bun.resolveSync('nitro-ui-runtime', renderer), () => ({}))

const { version } = await import('../node_modules/nitro-core/js/lib/commonjs/version.js')
const globals = globalThis as Record<string, unknown>
globals.__DEV__ ??= false
globals.NitroModulesProxy = { version, getHybridClass: () => FakeHybrid }
globals.nitroLayout = new Proxy(
  {},
  { get: (_target, key) => (key === 'NLNodeFromHandle' ? (ptr: number) => ptr : () => 0) },
)
