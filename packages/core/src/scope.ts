import { createContext, createElement, useCallback, useContext, useLayoutEffect, useRef, type RefAttributes } from 'react'
import { View, type ViewProps } from './components'
import type { CssView } from './CssView.nitro'

/** Internal node in the `<CSSScope>` ancestor chain. Its reference is stable across re-renders. */
export interface ScopeEntry {
  ptr: number | undefined
  parent: ScopeEntry | undefined
  listeners: Set<() => void>
}

export const ScopeContext = createContext<ScopeEntry | undefined>(undefined)

/**
 * Returns the `layoutNodePtr` of the nearest mounted `<CSSScope>`, or `undefined` to fall back
 * to `:root` when no enclosing scope has mounted yet.
 */
export function resolveScopePtr(entry: ScopeEntry | undefined): number | undefined {
  let cur = entry
  while (cur !== undefined) {
    if (cur.ptr !== undefined) return cur.ptr
    cur = cur.parent
  }
  return undefined
}

/** Props of {@link CSSScope}: all props of {@link View} plus an optional `ref` to the native view. */
export type CSSScopeProps = ViewProps & RefAttributes<CssView>

/**
 * A {@link View} that exposes its layout node as the default target for descendant
 * {@link useCSSVariable} calls (without needing a `ref`). Ordinary {@link View}s never create or
 * read React Context, so only subtrees wrapped in `<CSSScope>` pay for it.
 */
export function CSSScope({ ref, children, ...props }: CSSScopeProps) {
  const parent = useContext(ScopeContext)
  const entryRef = useRef<ScopeEntry | null>(null)
  if (entryRef.current === null) {
    entryRef.current = { ptr: undefined, parent, listeners: new Set() }
  } else {
    entryRef.current.parent = parent
  }
  const entry = entryRef.current
  const userRef = useRef(ref)
  userRef.current = ref
  const viewRef = useRef<CssView | null>(null)
  const appliedRef = useRef<CSSScopeProps['ref']>(undefined)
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
      ;(prev as { current: CssView | null }).current = null
    }
  }, [])

  const attachUserRef = useCallback((target: CSSScopeProps['ref'], view: CssView) => {
    appliedRef.current = target
    if (typeof target === 'function') {
      const ret = target(view)
      userCleanupRef.current = typeof ret === 'function' ? ret : undefined
    } else if (target != null) {
      ;(target as { current: CssView | null }).current = view
    }
  }, [])

  // Handle `ref` prop swaps while the underlying View stays mounted (without flapping `entry.ptr`).
  useLayoutEffect(() => {
    const view = viewRef.current
    if (view !== null && appliedRef.current !== ref) {
      detachUserRef()
      attachUserRef(ref, view)
    }
  }, [ref, detachUserRef, attachUserRef])

  const mergedRef = useCallback(
    (view: CssView | null) => {
      const unmount = () => {
        viewRef.current = null
        detachUserRef()
        if (entry.ptr !== undefined) {
          entry.ptr = undefined
          for (const listener of [...entry.listeners]) listener()
        }
      }
      if (view === null) {
        unmount()
        return
      }
      viewRef.current = view
      const nextPtr = view.layoutNodePtr
      const changed = entry.ptr !== nextPtr
      entry.ptr = nextPtr
      attachUserRef(userRef.current, view)
      if (changed) {
        for (const listener of [...entry.listeners]) listener()
      }
      // React 19 ref cleanup function (ignored in React 18, which calls `mergedRef(null)` instead).
      return unmount
    },
    [entry, attachUserRef, detachUserRef],
  )

  return createElement(
    ScopeContext.Provider,
    { value: entry },
    createElement(View, { ...props, ref: mergedRef }, children),
  )
}
