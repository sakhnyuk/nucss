// Shared Web automatic JSX runtime (`@nucss/rn-shared/web/jsx-runtime`).
// Pure ESM JavaScript so stock Node.js >=22.18 can load it directly from `node_modules/`.
//
// - Intrinsic DOM elements (`typeof type === 'string'`), `Fragment`/symbols, `<CSSScope>`, and
//   ordinary user React/DOM components pass through untouched (zero allocation, zero `__nuc*` props).
// - Real `react-native-web` host components (and components explicitly registered via
//   `registerCssTarget(Component)` on Web):
//   - Non-empty `className` (and `contentContainerClassName` / `columnWrapperClassName`) is
//     converted into a namespaced `react-native-web` `{ $$css: true, '$$nuc:...': ... }` style
//     entry prepended before the caller's `style` so inline styles keep priority.
//   - `data-*` props are mapped to camelCase keys in `dataSet` (merged with any existing `dataSet`)
//     so `react-native-web`'s `createDOMProps` emits the `data-*` DOM attributes.
import { Fragment, jsx as reactJsx, jsxs as reactJsxs } from 'react/jsx-runtime'
import { adaptWebTargetProps } from './targets.js'

export { Fragment }

export function jsx(type, props, key) {
  return reactJsx(type, adaptWebTargetProps(type, props), key)
}

export function jsxs(type, props, key) {
  return reactJsxs(type, adaptWebTargetProps(type, props), key)
}
