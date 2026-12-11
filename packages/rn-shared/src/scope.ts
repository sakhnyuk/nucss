// `<CSSScope>` for `@nucss/rn-lite` — exposes a Fabric host `View` as the default target for
// descendant `useCSSVariable` calls without requiring a `ref`.
//
// Ordinary `<View>` elements never create or read React Context; only subtrees wrapped in
// `<CSSScope>` pay for context propagation.
//
// Preserves the B2 Node.js import invariant (zero static value imports from `'react-native'`)
// and never retains Fabric `ShadowNodeWrapper` instances across renders.
import {
  createContext,
  createElement,
  forwardRef,
  useCallback,
  useContext,
  useLayoutEffect,
  useRef,
  type ComponentType,
  type ReactNode,
  type Ref,
} from 'react'
import type { ViewProps } from 'react-native'
import { loadReactNative } from './environment.ts'
import { transformNucProps, type CSSVars, type NucExtraProps } from './props.ts'

/**
 * Any React Native Fabric host instance (e.g. `View`, `Text`, `ScrollView`, `Image`, `TextInput`),
 * numeric React tag, or explicit `{ surfaceId, tag }` descriptor accepted by `getCSSVariable` / `useCSSVariable`.
 */
export type CSSVariableTarget = number | object

/** Internal node in the `<CSSScope>` ancestor chain. Its identity is stable across re-renders. */
export interface ScopeEntry {
  /** Stable public host instance (never a cached `ShadowNodeWrapper`). */
  target: CSSVariableTarget | undefined
  parent: ScopeEntry | undefined
  listeners: Set<() => void>
}

export const ScopeContext = createContext<ScopeEntry | undefined>(undefined)

/**
 * Returns the host target of the nearest mounted `<CSSScope>`, or `undefined` to fall back
 * to `:root` when no enclosing scope has mounted yet.
 */
export function resolveScopeTarget(entry: ScopeEntry | undefined): CSSVariableTarget | undefined {
  let cur = entry
  while (cur !== undefined) {
    if (cur.target !== undefined) return cur.target
    cur = cur.parent
  }
  return undefined
}

type ViewStyleWithVars = ViewProps['style'] | (NonNullable<ViewProps['style']> & CSSVars) | CSSVars

export type CSSScopeProps = Omit<ViewProps, 'style' | 'children'> &
  NucExtraProps & {
    style?: ViewStyleWithVars
    children?: ReactNode
    ref?: Ref<CSSVariableTarget>
  }

let cachedViewComponent: ComponentType<Record<string, unknown>> | string | undefined
let testViewComponentOverride: ComponentType<Record<string, unknown>> | string | undefined

function getHostViewComponent(): ComponentType<Record<string, unknown>> | string {
  if (testViewComponentOverride !== undefined) {
    return testViewComponentOverride
  }
  if (cachedViewComponent === undefined) {
    const rn = loadReactNative()
    if (rn?.View !== undefined) {
      cachedViewComponent = rn.View as ComponentType<Record<string, unknown>>
    } else {
      return 'View'
    }
  }
  return cachedViewComponent
}

/** Overrides the underlying host View component rendered by `<CSSScope>` (for tests). */
export function setScopeViewComponentForTests(
  component: ComponentType<Record<string, unknown>> | string | undefined,
): void {
  testViewComponentOverride = component
}

/**
 * Creates a `<CSSScope>` component backed by `getDefaultHostView` (defaults to React Native's `View`,
 * or `CssView` in `@nucss/rn`).
 */
export function createCSSScope(
  getDefaultHostView?: () => ComponentType<Record<string, unknown>> | string,
) {
  const Scoped = forwardRef<CSSVariableTarget, CSSScopeProps>(function CSSScope(
    { children, ...rawProps },
    ref,
  ) {
    const parent = useContext(ScopeContext)
    const entryRef = useRef<ScopeEntry | null>(null)
    if (entryRef.current === null) {
      entryRef.current = { target: undefined, parent, listeners: new Set() }
    } else {
      entryRef.current.parent = parent
    }
    const entry = entryRef.current

    const userRef = useRef(ref)
    userRef.current = ref
    const viewRef = useRef<CSSVariableTarget | null>(null)
    const appliedRef = useRef<Ref<CSSVariableTarget> | undefined>(undefined)
    const userCleanupRef = useRef<(() => void) | undefined>(undefined)

    const detachUserRef = useCallback(() => {
      const prev = appliedRef.current
      const cleanup = userCleanupRef.current
      appliedRef.current = undefined
      userCleanupRef.current = undefined
      if (cleanup !== undefined) {
        cleanup()
      } else if (typeof prev === 'function') {
        prev(null)
      } else if (prev != null) {
        ;(prev as { current: CSSVariableTarget | null }).current = null
      }
    }, [])

    const attachUserRef = useCallback(
      (targetRef: Ref<CSSVariableTarget> | undefined, view: CSSVariableTarget) => {
        appliedRef.current = targetRef
        if (typeof targetRef === 'function') {
          const ret = targetRef(view)
          userCleanupRef.current = typeof ret === 'function' ? ret : undefined
        } else if (targetRef != null) {
          ;(targetRef as { current: CSSVariableTarget | null }).current = view
        }
      },
      [],
    )

    // Handle `ref` prop swaps while the underlying View stays mounted (without flapping `entry.target`).
    useLayoutEffect(() => {
      const view = viewRef.current
      if (view !== null && appliedRef.current !== ref) {
        detachUserRef()
        attachUserRef(ref, view)
      }
    }, [ref, detachUserRef, attachUserRef])

    const mergedRef = useCallback(
      (view: CSSVariableTarget | null) => {
        const unmount = () => {
          viewRef.current = null
          detachUserRef()
          if (entry.target !== undefined) {
            entry.target = undefined
            for (const listener of [...entry.listeners]) listener()
          }
        }
        if (view === null) {
          unmount()
          return
        }
        viewRef.current = view
        const changed = entry.target !== view
        entry.target = view
        attachUserRef(userRef.current, view)
        if (changed) {
          for (const listener of [...entry.listeners]) listener()
        }
        // React 19 ref cleanup function (ignored in React 18, which invokes `mergedRef(null)`).
        return unmount
      },
      [entry, attachUserRef, detachUserRef],
    )

    const normalizedProps = transformNucProps(rawProps as Record<string, unknown>)
    const HostView =
      testViewComponentOverride !== undefined
        ? testViewComponentOverride
        : getDefaultHostView !== undefined
          ? getDefaultHostView()
          : getHostViewComponent()

    return createElement(
      ScopeContext.Provider,
      { value: entry },
      createElement(HostView, { ...normalizedProps, ref: mergedRef }, children),
    )
  })
  Scoped.displayName = 'CSSScope'
  return Scoped
}

/**
 * A thin wrapper over React Native `View` that exposes its host instance as the default target
 * for descendant `useCSSVariable(name)` calls (without needing a `ref`).
 */
export const CSSScope = createCSSScope()
