// Shared early initialization factory executed before `ReactFabric` (injected via Metro's
// `serializer.getModulesRunBeforeMainModule` and statically imported by `jsx-runtime`).
//
// 1. Installs the native TurboModule (`NativeNucRnLite` / `NativeNucRn` -> binds `global.__nucRn`).
// 2. Installs the B1 Fabric JS hooks (`installRnRuntime()`).
// Both steps are idempotent across Fast Refresh reloads and safe in Jest/Node environments.
import { installRnRuntime, type InstallRuntimeOptions } from './runtime.ts'
import { flushDocumentElementToNative } from './document.ts'
import {
  connectEnvironment,
  flushEnvironmentToNative,
  type EnvironmentHost,
} from './environment.ts'
import { setNucssPackageName } from './nativeRuntime.ts'
import { flushPendingCssTargets } from './targets.ts'

export interface NativeInstallableModule {
  install?: () => boolean
}

export interface CreateBootstrapConfig {
  /** Package name for diagnostics (`'@nucss/rn-lite'` or `'@nucss/rn'`). */
  packageName: string
  /** Native TurboModule name (`'NucRnLite'` or `'NucRn'`). */
  moduleName: string
  /** Global symbol tracking idempotent bootstrap state across Fast Refresh reloads. */
  bootstrappedSymbol?: symbol
  /** Optional lazy loader for the package's TurboModule spec. */
  loadNativeModule?: () => NativeInstallableModule | null | undefined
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

/**
 * Creates a package-specific idempotent bootstrap function (`bootstrapRnLite` or `bootstrapRn`).
 */
export function createBootstrap(
  config: CreateBootstrapConfig,
): (options?: BootstrapOptions) => boolean {
  const {
    packageName,
    moduleName,
    bootstrappedSymbol = Symbol.for(`nucss.${moduleName}.bootstrapped`),
    loadNativeModule,
  } = config

  function installNativeModule(): void {
    try {
      if (loadNativeModule !== undefined) {
        const nativeMod = loadNativeModule()
        if (nativeMod?.install !== undefined) {
          nativeMod.install()
          return
        }
      }
      const turboProxy = (
        globalThis as { __turboModuleProxy?: (name: string) => NativeInstallableModule | null }
      ).__turboModuleProxy
      turboProxy?.(moduleName)?.install?.()
    } catch {
      // Expected in non-native environments (Jest / Bun / Node).
    }
  }

  return function bootstrap(options?: BootstrapOptions): boolean {
    setNucssPackageName(packageName)

    const g = globalThis as Record<symbol, unknown>
    if (g[bootstrappedSymbol] === true) {
      flushPendingCssTargets()
      return true
    }

    installNativeModule()

    // The Fabric functions are wrapped before anything else here reads `react-native`: its modules can load the
    // renderer (`AccessibilityInfo`, read by connectEnvironment, loads `RendererProxy`), which keeps the functions it
    // finds when it loads.
    if ((globalThis as { __DEV__?: boolean }).__DEV__ === true && rendererLoadedBeforeBootstrap()) {
      console.error(
        `[${packageName}] React Native's renderer loaded before the ${packageName} bootstrap, so \`className\` styles ` +
          `nothing. withNucss (metro.config.js) runs the bootstrap right after React Native's setup; a module that ` +
          `runs before it imports the renderer (anything that loads \`react-native\`'s Image or a native component). ` +
          `Wrap the config with withNucss last, or import '${packageName}/bootstrap' before that module.`,
      )
    }
    let installed = false
    try {
      installed = installRnRuntime(options)
    } catch (error) {
      if ((globalThis as { __DEV__?: boolean }).__DEV__ === true) {
        const msg = error instanceof Error ? error.message : String(error)
        console.warn(`[${packageName}] B1 runtime bootstrap skipped: ${msg}`)
      }
    }

    flushPendingCssTargets()
    flushDocumentElementToNative()
    if (!connectEnvironment(options?.environmentHost)) {
      flushEnvironmentToNative()
    }

    if (installed) {
      g[bootstrappedSymbol] = true
    }
    return installed
  }
}
