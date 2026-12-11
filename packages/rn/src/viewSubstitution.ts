// Transparent `<View>` -> `<CssView>` substitution helper for `@nucss/rn`'s JSX runtimes.
//
// Lazily resolves `View` from `'react-native'` only on the first function/object JSX render
// (strictly after `bootstrapRn()`), preserving the B2 Node.js import invariant and avoiding
// premature `ReactFabric` initialization.
import { loadReactNative } from '@nucss/rn-shared/native/environment'
import { CssView } from './CssView.ts'

let cachedRnView: unknown
let testRnViewOverride: unknown

function getRnView(): unknown {
  if (testRnViewOverride !== undefined) {
    return testRnViewOverride
  }
  if (cachedRnView !== undefined) {
    return cachedRnView
  }
  const rn = loadReactNative()
  if (rn?.View != null) {
    cachedRnView = rn.View
    return cachedRnView
  }
  return undefined
}

/**
 * Replaces React Native's stock `View` with `CssView` so neighbouring/nested `<View>` elements
 * form a continuous Taffy layout island. Never recurses on `CssView`, never touches strings,
 * symbols, `Fragment`, or third-party components.
 */
export function resolveElementType(type: unknown): unknown {
  if (typeof type !== 'function' && (typeof type !== 'object' || type === null)) {
    return type
  }
  if (type === CssView) {
    return CssView
  }
  const rnView = getRnView()
  if (rnView !== undefined && type === rnView) {
    return CssView
  }
  return type
}

/** Overrides the `View` reference recognized for `<View>` -> `<CssView>` substitution (for tests). */
export function setRnViewForTests(view: unknown): void {
  testRnViewOverride = view
}

/** Clears cached `View` resolution (for tests). */
export function resetRnViewCacheForTests(): void {
  cachedRnView = undefined
  testRnViewOverride = undefined
}
