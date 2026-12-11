// Public Wave 1 API of `@nucss/rn-lite`.
import type {} from './types.d.ts'

export { bootstrapRnLite } from './bootstrap.ts'
export {
  decodeFlatMap,
  encodeFlatMap,
  getNativeRuntime,
  NUC_ENTRY_SEP,
  NUC_RECORD_SEP,
  NUC_RN_JSI_ABI_VERSION,
  NucInlineFlag,
  tryGetNativeRuntime,
  type NucInlineFlagBits,
  type NucRnCommitMetrics,
  type NucRnEnvironment,
  type NucRnMotionMetrics,
  type NucRnRuntime,
  type NucRnRuntimeMetrics,
} from './nativeRuntime.ts'
export {
  RN_PRIVATE_INTERFACE_PATHS,
  resolveRnPrivateInterface,
  type ModuleLoader,
  type RnFabricUIManager,
  type RnPrivateInterface,
  type RnViewConfig,
  type RnViewConfigRegistry,
} from './privateInterface.ts'
export {
  isCustomProp,
  NUC_ATTRS_PROP,
  NUC_INLINE_FLAGS_PROP,
  NUC_INLINE_KEYS_PROP,
  NUC_VARS_PROP,
  transformNucProps,
  type CSSVars,
  type CSSVarValue,
  type NucDataAttributes,
  type NucExtraProps,
} from './props.ts'
export {
  MOTION_EVENT_PROP_KEYS,
  NucMotionEventKind,
  resetMotion,
  type AnimationEvent,
  type MotionEventPropKey,
  type NucMotionEventProps,
  type ResetMotionOptions,
  type TransitionEvent,
} from './motionEvents.ts'
export {
  B1_INSTALLED_SYMBOL,
  installRnLiteRuntime,
  patchViewConfig,
  type InstallRuntimeOptions,
} from './runtime.ts'
export { decodeBase64, registerEncodedStyles, registerStyles } from './sheet.ts'
export { withCss, type WithCssProps } from './withCss.ts'
export {
  flushPendingCssTargets,
  registerCssTarget,
  TARGET_FLAG_INVALIDATE_SVG_ON_COLOR,
  TARGET_FLAG_SKIP_BACKGROUND_COLOR,
  TARGET_FLAG_SKIP_LAYOUT,
  TARGET_FLAG_SKIP_OPACITY,
  TARGET_FLAG_SKIP_STANDARD_VISUALS,
  type CssTargetChannel,
  type CssTargetComponentKind,
  type CssTargetConfig,
  type CssTargetPropMapping,
} from './targets.ts'
export {
  documentElement,
  type DocumentClassList,
  type DocumentElement,
  type DocumentStyle,
} from './document.ts'
export {
  connectEnvironment,
  disconnectEnvironment,
  getColorSchemePreference,
  setColorScheme,
  setSafeAreaInsets,
  type ColorSchemeName,
  type ColorSchemePreference,
  type EnvironmentHost,
  type SafeAreaInsets,
} from './environment.ts'
export {
  CSSScope,
  type CSSScopeProps,
  type CSSVariableTarget,
} from './scope.ts'
export {
  getCSSVariable,
  subscribeCSSValues,
  useColorScheme,
  useCSSVariable,
  type CSSVariableRef,
  type CSSVariableValue,
} from './values.ts'
