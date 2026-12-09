// Early initialization module executed before `ReactFabric` (injected via Metro's
// `serializer.getModulesRunBeforeMainModule` and statically imported by `jsx-runtime`).
//
// 1. Installs the native TurboModule (`NativeNucRnLite.install()` -> binds `global.__nucRn`).
// 2. Installs the B1 Fabric JS hooks (`installRnLiteRuntime()`).
// Both steps are idempotent across Fast Refresh reloads and safe in Jest/Node environments.
import { installRnLiteRuntime } from './runtime.ts'
import { flushDocumentElementToNative } from './document.ts'
import { connectEnvironment } from './environment.ts'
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

export function bootstrapRnLite(): boolean {
  const g = globalThis as Record<symbol, unknown>
  if (g[BOOTSTRAPPED_SYMBOL] === true) {
    /* === rn-targets-states === */
    flushPendingCssTargets()
    /* === /rn-targets-states === */
    return true
  }

  let installed = false
  installNativeModule()
  flushPendingCssTargets()
  flushDocumentElementToNative()
  connectEnvironment()

  try {
    installed = installRnLiteRuntime()
  } catch (error) {
    if ((globalThis as { __DEV__?: boolean }).__DEV__ === true) {
      const msg = error instanceof Error ? error.message : String(error)
      console.warn(`[@nucss/rn-lite] B1 runtime bootstrap skipped: ${msg}`)
    }
  }

  if (installed) {
    g[BOOTSTRAPPED_SYMBOL] = true
  }
  return installed
}

bootstrapRnLite()
