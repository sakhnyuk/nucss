// `import './app.css'`: with the package's types comes the declaration that lets TypeScript accept it.
/// <reference path="../css.d.ts" />
export { View, Text, type ViewProps, type ViewStyleProps, type TextProps, type CssLayoutProps } from './components'
export { TextInput, type TextInputProps } from './TextInput'
export { ScrollView, type ScrollViewProps } from './ScrollView'
export type { ScrollEvent } from 'nitro-ui-renderer'
export { Image, type ImageProps } from './Image'
export { registerStyles, Element } from './engine'
export {
  useCSSVariable,
  getCSSVariable,
  useColorScheme,
  subscribeCSSValues,
  type CSSVariableValue,
  type CSSVariableTarget,
  type CSSVariableRef,
} from './values'
export { CSSScope, type CSSScopeProps } from './scope'
export type { CSSVars, CSSVarValue } from './inlineVars'
export type { MotionEventProps, TransitionEvent, AnimationEvent } from './motionEvents'
export type { AttributeProps, DataAttributes, DisabledProps } from './attributes'
export type { Dir } from './dir'
export { CssEngine } from './CssEngine.nitro'
export { StateTracker } from './StateTracker.nitro'
export { CssView, type CssLinearGradient, type CssBoxShadow } from './CssView.nitro'
export { documentElement, type DocumentElement, type DocumentClassList, type DocumentStyle } from './document'
