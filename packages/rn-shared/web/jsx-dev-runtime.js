// Shared Web automatic JSX dev runtime (`@nucss/rn-shared/web/jsx-dev-runtime`).
// Pure ESM JavaScript so stock Node.js >=22.18 can load it directly from `node_modules/`.
//
// Matches `web/jsx-runtime.js`: passes DOM elements, `Fragment`, and ordinary user components
// untouched, and adapts `className` / `data-*` only for `react-native-web` host components and
// components explicitly registered via `registerCssTarget(Component)` on Web.
import { Fragment, jsxDEV as reactJsxDEV } from 'react/jsx-dev-runtime'
import { adaptWebTargetProps } from './targets.js'

export { Fragment }

export function jsxDEV(type, props, key, isStaticChildren, source, self) {
  return reactJsxDEV(
    type,
    adaptWebTargetProps(type, props),
    key,
    isStaticChildren,
    source,
    self,
  )
}
