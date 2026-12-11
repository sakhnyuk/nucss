import type {
  ComponentPropsWithRef,
  ComponentType,
  ForwardRefExoticComponent,
  PropsWithoutRef,
  RefAttributes,
} from 'react'
import type {} from '../types/src/types.d.ts'
import type {
  NucInlineFlagBits,
  NucRnCommitMetrics,
  NucRnEnvironment,
  NucRnMotionMetrics,
  NucRnRuntime,
  NucRnRuntimeMetrics,
} from '../types/src/nativeRuntime.d.ts'
import type {
  ModuleLoader,
  RnFabricUIManager,
  RnPrivateInterface,
  RnViewConfig,
  RnViewConfigRegistry,
} from '../types/src/privateInterface.d.ts'
import type {
  CSSVars,
  CSSVarValue,
  NucDataAttributes,
  NucExtraProps,
} from '../types/src/props.d.ts'
import type {
  AnimationEvent,
  MotionEventPropKey,
  NucMotionEventProps,
  ResetMotionOptions,
  TransitionEvent,
} from '../types/src/motionEvents.d.ts'
import type { InstallRuntimeOptions } from '../types/src/runtime.d.ts'
import type { WithCssProps } from '../types/src/withCss.d.ts'
import type {
  CssTargetChannel,
  CssTargetComponentKind,
  CssTargetConfig,
  CssTargetPropMapping,
} from '../types/src/targets.d.ts'
import type {
  DocumentClassList,
  DocumentElement,
  DocumentStyle,
} from '../types/src/document.d.ts'
import type {
  ColorSchemeName,
  ColorSchemePreference,
  EnvironmentHost,
  SafeAreaInsets,
} from '../types/src/environment.d.ts'
import type { CSSScopeProps, CSSVariableTarget } from '../types/src/scope.d.ts'
import type { CSSVariableRef, CSSVariableValue } from '../types/src/values.d.ts'

export { bootstrapRn, bootstrapRnLite } from './bootstrap.d.ts'
export { decodeBase64, registerEncodedStyles, registerStyles } from './sheet.d.ts'

export type {
  NucInlineFlagBits,
  NucRnCommitMetrics,
  NucRnEnvironment,
  NucRnMotionMetrics,
  NucRnRuntime,
  NucRnRuntimeMetrics,
  AnimationEvent,
  MotionEventPropKey,
  NucMotionEventProps,
  ResetMotionOptions,
  TransitionEvent,
  ModuleLoader,
  RnFabricUIManager,
  RnPrivateInterface,
  RnViewConfig,
  RnViewConfigRegistry,
  CSSVars,
  CSSVarValue,
  NucDataAttributes,
  NucExtraProps,
  InstallRuntimeOptions,
  WithCssProps,
  CssTargetChannel,
  CssTargetComponentKind,
  CssTargetConfig,
  CssTargetPropMapping,
  DocumentClassList,
  DocumentElement,
  DocumentStyle,
  ColorSchemeName,
  ColorSchemePreference,
  EnvironmentHost,
  SafeAreaInsets,
  CSSScopeProps,
  CSSVariableTarget,
  CSSVariableRef,
  CSSVariableValue,
}

export declare const NUC_RN_JSI_ABI_VERSION: 1
export declare const NUC_RECORD_SEP: '\x1e'
export declare const NUC_ENTRY_SEP: '\x1f'

export declare const NucInlineFlag: {
  readonly None: 0
  readonly ExplicitColor: 1
  readonly HasInlineStyle: 2
  readonly HasDisabledProp: 4
  readonly Disabled: 8
  readonly Inert: 16
  readonly Checked: 32
  readonly Invalid: 64
  readonly HasChangeHandler: 128
}

export declare const NUC_ATTRS_PROP: '__nucAttrs'
export declare const NUC_VARS_PROP: '__nucVars'
export declare const NUC_INLINE_FLAGS_PROP: '__nucInlineFlags'
export declare const NUC_INLINE_KEYS_PROP: '__nucInlineKeys'

export declare const B1_INSTALLED_SYMBOL: symbol

export declare const TARGET_FLAG_SKIP_BACKGROUND_COLOR: 1
export declare const TARGET_FLAG_SKIP_OPACITY: 2
export declare const TARGET_FLAG_SKIP_STANDARD_VISUALS: 4
export declare const TARGET_FLAG_SKIP_LAYOUT: 8
export declare const TARGET_FLAG_INVALIDATE_SVG_ON_COLOR: 16

export declare const RN_PRIVATE_INTERFACE_PATHS: readonly [
  'react-native/react-private-interface',
  'react-native/Libraries/ReactPrivate/ReactNativePrivateInterface',
]

export declare function encodeFlatMap(entries: Record<string, string>): string
export declare function decodeFlatMap(encoded: string | null | undefined): Record<string, string>

export declare function tryGetNativeRuntime(): NucRnRuntime | undefined
export declare function getNativeRuntime(): NucRnRuntime
export declare function resolveRnPrivateInterface(loader?: ModuleLoader): RnPrivateInterface

export declare function isCustomProp(name: string): boolean
export declare function transformNucProps<P>(props: P): P
export declare function installRnRuntime(options?: InstallRuntimeOptions): boolean
export declare function installRnLiteRuntime(options?: InstallRuntimeOptions): boolean
export declare function patchViewConfig(
  viewConfig: RnViewConfig | undefined,
): RnViewConfig | undefined

export declare function registerCssTarget(
  componentNameOrNames: string | readonly string[],
  config: CssTargetConfig,
): void
export declare function registerCssTarget(
  componentOrComponents: ComponentType<any> | readonly ComponentType<any>[],
  config?: CssTargetConfig,
): void
export declare function flushPendingCssTargets(runtimeOverride?: NucRnRuntime): number

export declare function connectEnvironment(host?: EnvironmentHost): boolean
export declare function disconnectEnvironment(): void
export declare function setColorScheme(preference: ColorSchemePreference): void
export declare function getColorSchemePreference(): ColorSchemePreference
export declare function setSafeAreaInsets(insets: SafeAreaInsets): void

export declare function withCss<C extends ComponentType<any>>(
  Component: C,
): ForwardRefExoticComponent<
  PropsWithoutRef<WithCssProps<ComponentPropsWithRef<C>>> &
    RefAttributes<ComponentPropsWithRef<C> extends { ref?: infer R } ? R : unknown>
>

export declare function subscribeCSSValues(listener: () => void): () => void
export declare const documentElement: DocumentElement
export declare function getCSSVariable(name: string, target?: CSSVariableRef): CSSVariableValue

export declare const CSSScope: ForwardRefExoticComponent<
  PropsWithoutRef<CSSScopeProps> & RefAttributes<CSSVariableTarget>
>

export declare function useCSSVariable(name: string, target?: CSSVariableRef): CSSVariableValue
export declare function useColorScheme(): ColorSchemeName

export declare const MOTION_EVENT_PROP_KEYS: readonly MotionEventPropKey[]
export declare const NucMotionEventKind: {
  readonly None: 0
  readonly TransitionRun: 1
  readonly TransitionStart: 2
  readonly TransitionEnd: 4
  readonly TransitionCancel: 8
  readonly AnimationStart: 16
  readonly AnimationIteration: 32
  readonly AnimationEnd: 64
  readonly AnimationCancel: 128
}
export declare function resetMotion(target: CSSVariableRef, options?: ResetMotionOptions): boolean
