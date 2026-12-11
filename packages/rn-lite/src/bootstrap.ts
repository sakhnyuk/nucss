// Early initialization module executed before `ReactFabric` (injected via Metro's
// `serializer.getModulesRunBeforeMainModule` and statically imported by `jsx-runtime`).
//
// 1. Installs the native TurboModule (`NativeNucRnLite.install()` -> binds `global.__nucRn`).
// 2. Installs the B1 Fabric JS hooks (`installRnLiteRuntime()`).
// Both steps are idempotent across Fast Refresh reloads and safe in Jest/Node environments.
import { installRnLiteRuntime, type InstallRuntimeOptions } from './runtime.ts'
import { flushDocumentElementToNative } from './document.ts'
import {
  connectEnvironment,
  flushEnvironmentToNative,
  type EnvironmentHost,
} from './environment.ts'
import { flushPendingCssTargets } from './targets.ts'

declare const require: ((id: string) => unknown) | undefined

const BOOTSTRAPPED_SYMBOL = Symbol.for('nucss.rnLite.bootstrapped')

function installNativeModule(): void {
  try {
    if (typeof require === 'function') {
      const mod = require('../specs/NativeNucRnLite.ts') as
        | { default?: { install?: () => boolean }; install?: () => boolean }
        | null
        | undefined
      const nativeMod = mod?.default ?? mod
      nativeMod?.install?.()
      return
    }
    const turboProxy = (
      globalThis as { __turboModuleProxy?: (name: string) => { install?: () => boolean } | null }
    ).__turboModuleProxy
    turboProxy?.('NucRnLite')?.install?.()
  } catch {
    // Expected in non-native environments (Jest / Bun / Node).
  }
}

const RENDERER_MODULE_RE = /[\\/]ReactFabric-(?:dev|prod|profiling)\.js$/

/**
 * Whether React Native's renderer had already loaded when the bootstrap ran (Metro development bundles only: their
 * `__r.getModules()` names each module). The renderer keeps the Fabric functions it finds when it loads, so it never
 * calls the wrapped ones, and `className` then styles nothing.
 */
export function rendererLoadedBeforeBootstrap(): boolean {
  const getModules = (globalThis as { __r?: { getModules?: () => unknown } }).__r?.getModules
  if (typeof getModules !== 'function') return false
  let modules: unknown
  try {
    modules = getModules()
  } catch {
    return false
  }
  const entries =
    modules instanceof Map ? Array.from(modules.values()) : Object.values((modules ?? {}) as Record<string, unknown>)
  return entries.some((mod) => {
    const m = mod as { isInitialized?: boolean; verboseName?: unknown } | null
    return m?.isInitialized === true && typeof m.verboseName === 'string' && RENDERER_MODULE_RE.test(m.verboseName)
  })
}

export interface BootstrapOptions extends InstallRuntimeOptions {
  /** The environment source in place of `react-native` (for unit tests): connectEnvironment's host. */
  environmentHost?: EnvironmentHost
}

export function bootstrapRnLite(options?: BootstrapOptions): boolean {
  const g = globalThis as Record<symbol, unknown>
  if (g[BOOTSTRAPPED_SYMBOL] === true) {
    /* === rn-targets-states === */
    flushPendingCssTargets()
    /* === /rn-targets-states === */
    return true
  }

  installNativeModule()

  // The Fabric functions are wrapped before anything else here reads `react-native`: its modules can load the
  // renderer (`AccessibilityInfo`, read by connectEnvironment, loads `RendererProxy`), which keeps the functions it
  // finds when it loads.
  if ((globalThis as { __DEV__?: boolean }).__DEV__ === true && rendererLoadedBeforeBootstrap()) {
    console.error(
      '[@nucss/rn-lite] React Native\'s renderer loaded before the @nucss/rn-lite bootstrap, so `className` styles ' +
        'nothing. withNucss (metro.config.js) runs the bootstrap right after React Native\'s setup; a module that ' +
        'runs before it imports the renderer (anything that loads `react-native`\'s Image or a native component). ' +
        'Wrap the config with withNucss last, or import \'@nucss/rn-lite/bootstrap\' before that module.',
    )
  }
  let installed = false
  try {
    installed = installRnLiteRuntime(options)
  } catch (error) {
    if ((globalThis as { __DEV__?: boolean }).__DEV__ === true) {
      const msg = error instanceof Error ? error.message : String(error)
      console.warn(`[@nucss/rn-lite] B1 runtime bootstrap skipped: ${msg}`)
    }
  }

  flushPendingCssTargets()
  flushDocumentElementToNative()
  if (!connectEnvironment(options?.environmentHost)) {
    flushEnvironmentToNative()
  }

  if (installed) {
    g[BOOTSTRAPPED_SYMBOL] = true
  }
  return installed
}

bootstrapRnLite()
