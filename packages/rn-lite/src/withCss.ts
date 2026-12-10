// Explicit opt-in wrapper for components when `jsxImportSource: '@nucss/rn-lite'` is not configured.
import { createElement, forwardRef, type ComponentPropsWithRef, type ComponentType, type ForwardRefExoticComponent, type PropsWithoutRef, type RefAttributes } from 'react'
import { transformNucElementProps, type CSSVars, type NucExtraProps } from './props.ts'

type WithCssStyle<S> = S extends undefined ? S : S | (S & CSSVars)

export type WithCssProps<P> = P &
  NucExtraProps &
  ('style' extends keyof P ? { style?: WithCssStyle<P['style']> } : { style?: CSSVars })

/**
 * Wraps any React Native or third-party component so it accepts `className`, `data-*`, `dir`,
 * `inert`, and `style={{ '--*': ... }}` without requiring `jsxImportSource: '@nucss/rn-lite'`.
 */
export function withCss<C extends ComponentType<any>>(
  Component: C,
): ForwardRefExoticComponent<
  PropsWithoutRef<WithCssProps<ComponentPropsWithRef<C>>> &
    RefAttributes<ComponentPropsWithRef<C> extends { ref?: infer R } ? R : unknown>
> {
  const Wrapped = forwardRef<unknown, Record<string, unknown>>((props, ref) => {
    const normalized = transformNucElementProps(Component, props)
    if (ref != null) {
      return createElement(Component, { ...normalized, ref })
    }
    return createElement(Component, normalized)
  })

  const innerName = Component.displayName || Component.name || 'Component'
  Wrapped.displayName = `withCss(${innerName})`

  return Wrapped as unknown as ForwardRefExoticComponent<
    PropsWithoutRef<WithCssProps<ComponentPropsWithRef<C>>> &
      RefAttributes<ComponentPropsWithRef<C> extends { ref?: infer R } ? R : unknown>
  >
}
