// Automatic JSX runtime (`jsxImportSource: '@nucss/rn'`) for production builds.
// Statically imports `./src/bootstrap.ts` so the B1 initializer is always present in Metro's
// module graph (bare React Native and Expo Router), and transparently substitutes React Native's
// `<View>` with `<CssView>`.
import './src/bootstrap.ts'
import type {} from './src/types.d.ts'
import * as ReactJSXRuntime from 'react/jsx-runtime'
import { transformNucElementProps } from '@nucss/rn-shared/native/props'
import { CssView } from './src/CssView.ts'
import { resolveElementType } from './src/viewSubstitution.ts'

export { Fragment } from 'react/jsx-runtime'
export type { JSX } from 'react/jsx-runtime'

export function jsx(type: unknown, props: Record<string, unknown>, key?: string): unknown {
  if (type === ReactJSXRuntime.Fragment || typeof type === 'symbol') {
    return ReactJSXRuntime.jsx(type as never, props, key)
  }
  const resolvedType = resolveElementType(type)
  // `CssView` runs `transformNucProps` itself on render; avoid transforming twice on `<View>` / `<CssView>`.
  const nextProps = resolvedType === CssView ? props : transformNucElementProps(resolvedType, props)
  return ReactJSXRuntime.jsx(resolvedType as never, nextProps, key)
}

export function jsxs(type: unknown, props: Record<string, unknown>, key?: string): unknown {
  if (type === ReactJSXRuntime.Fragment || typeof type === 'symbol') {
    return ReactJSXRuntime.jsxs(type as never, props, key)
  }
  const resolvedType = resolveElementType(type)
  const nextProps = resolvedType === CssView ? props : transformNucElementProps(resolvedType, props)
  return ReactJSXRuntime.jsxs(resolvedType as never, nextProps, key)
}
