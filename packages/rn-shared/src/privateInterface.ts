// Resolver for React Native's private interface across RN 0.88+ (`react-native/react-private-interface`)
// and RN 0.82–0.87 (`react-native/Libraries/ReactPrivate/ReactNativePrivateInterface`).
//
// Under Metro, `withNucss()` redirects imports of this module at bundle time directly to the
// single private interface file present in the project's installed `react-native` version, so
// Metro never evaluates missing static `require()` targets. Outside Metro (Jest / Bun / Node),
// `resolveRnPrivateInterface()` loads dynamically in the same version order.

import { getNucssPackageName } from './nativeRuntime.ts'

export interface RnViewConfig {
  validAttributes?: Record<string, unknown>
  [key: string]: unknown
}

export interface RnViewConfigRegistry {
  get?: (name: string) => RnViewConfig | undefined
  register?: (name: string, callback: () => RnViewConfig) => unknown
}

export interface RnFabricUIManager {
  createNode?: (
    tag: number,
    viewName: string,
    surfaceId: number,
    propsPayload: Record<string, unknown> | null,
    internalInstanceHandle: unknown,
  ) => unknown
  cloneNodeWithNewProps?: (
    shadowNodeWrapper: unknown,
    updatePayload: Record<string, unknown> | null,
  ) => unknown
  cloneNodeWithNewChildrenAndProps?: (...args: unknown[]) => unknown
  completeRoot?: (surfaceId: number, rootChildSet: unknown) => void
  [key: string]: unknown
}

export interface RnPrivateInterface {
  ReactNativeViewConfigRegistry?: RnViewConfigRegistry
  fabricUIManager?: RnFabricUIManager
  [key: string]: unknown
}

export const RN_PRIVATE_INTERFACE_PATHS = [
  'react-native/react-private-interface',
  'react-native/Libraries/ReactPrivate/ReactNativePrivateInterface',
] as const

export type ModuleLoader = (specifier: string) => unknown

function unwrapInterface(mod: unknown): RnPrivateInterface | undefined {
  if (mod == null || typeof mod !== 'object') return undefined
  const obj = mod as Record<string, unknown>
  if ('ReactNativeViewConfigRegistry' in obj || 'fabricUIManager' in obj) {
    return obj as RnPrivateInterface
  }
  const def = obj.default
  if (def != null && typeof def === 'object') {
    const defObj = def as Record<string, unknown>
    if ('ReactNativeViewConfigRegistry' in defObj || 'fabricUIManager' in defObj) {
      return defObj as RnPrivateInterface
    }
  }
  return undefined
}

/**
 * Resolves React Native's private interface using the given `loader` (defaults to dynamic
 * `require`). Tries RN 0.88+ first, then falls back to RN 0.82–0.87.
 */
export function resolveRnPrivateInterface(loader?: ModuleLoader): RnPrivateInterface {
  const load: ModuleLoader =
    loader ??
    ((specifier: string) => {
      // Dynamic lookup prevents Metro's static dependency extractor from treating fallback paths
      // as hard bundle requirements when this module is not redirected.
      const dynamicRequire = (globalThis as { require?: ModuleLoader }).require
      if (typeof dynamicRequire !== 'function') {
        throw new Error(`dynamic require is unavailable for "${specifier}"`)
      }
      return dynamicRequire(specifier)
    })

  const errors: string[] = []
  for (const specifier of RN_PRIVATE_INTERFACE_PATHS) {
    try {
      const loaded = unwrapInterface(load(specifier))
      if (loaded !== undefined) return loaded
      errors.push(`${specifier}: missing ReactNativeViewConfigRegistry / fabricUIManager`)
    } catch (error) {
      errors.push(`${specifier}: ${error instanceof Error ? error.message : String(error)}`)
    }
  }

  const pkg = getNucssPackageName()
  throw new Error(
    `[${pkg}] Could not locate React Native's private interface. ` +
      `${pkg} requires React Native >=0.86.3 <0.90.0 with New Architecture (Fabric) enabled.\n` +
      `Tried:\n  - ${errors.join('\n  - ')}`,
  )
}
