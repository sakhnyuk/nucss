// Minimal React Native type stubs for monorepo `tsc --noEmit` (excluded from published npm files).
declare module 'react-native' {
  export interface TurboModule {}

  export const TurboModuleRegistry: {
    get<T extends TurboModule>(name: string): T | null
    getEnforcing<T extends TurboModule>(name: string): T
  }

  export interface ViewStyle {
    backgroundColor?: string
    padding?: number
    flexDirection?: 'row' | 'column' | 'row-reverse' | 'column-reverse'
    opacity?: number
  }

  export interface TextStyle extends ViewStyle {
    color?: string
    fontSize?: number
  }

  export interface ImageStyle extends ViewStyle {
    tintColor?: string
  }

  export type StyleProp<T> = T | null | undefined | false | readonly StyleProp<T>[]

  export interface ViewProps {
    style?: StyleProp<ViewStyle>
    nativeID?: string
    role?: string
    'aria-label'?: string
    children?: unknown
  }

  export interface TextProps {
    style?: StyleProp<TextStyle>
    children?: unknown
  }

  export interface ImageProps {
    style?: StyleProp<ImageStyle>
  }

  export interface ImageBackgroundProps {
    source?: unknown
    style?: StyleProp<ViewStyle>
    imageStyle?: StyleProp<ImageStyle>
    children?: unknown
  }

  export interface SafeAreaViewProps {
    style?: StyleProp<ViewStyle>
    children?: unknown
  }

  export interface KeyboardAvoidingViewProps {
    style?: StyleProp<ViewStyle>
    contentContainerStyle?: StyleProp<ViewStyle>
    behavior?: 'height' | 'position' | 'padding'
    children?: unknown
  }

  export interface TextInputProps {
    style?: StyleProp<TextStyle>
    editable?: boolean
  }

  export interface PressableProps {
    style?: StyleProp<ViewStyle>
    disabled?: boolean
    children?: unknown
  }

  export interface ScrollViewProps {
    style?: StyleProp<ViewStyle>
    contentContainerStyle?: StyleProp<ViewStyle>
    children?: unknown
  }

  /* === rn-targets-states === */
  export interface VirtualizedListProps<ItemT> {
    data?: unknown
    style?: StyleProp<ViewStyle>
    contentContainerStyle?: StyleProp<ViewStyle>
    ListHeaderComponentStyle?: StyleProp<ViewStyle>
    ListFooterComponentStyle?: StyleProp<ViewStyle>
    renderItem?: (info: { item: ItemT }) => unknown
  }

  export interface FlatListProps<ItemT> {
    data?: readonly ItemT[] | null
    style?: StyleProp<ViewStyle>
    contentContainerStyle?: StyleProp<ViewStyle>
    columnWrapperStyle?: StyleProp<ViewStyle>
    ListHeaderComponentStyle?: StyleProp<ViewStyle>
    ListFooterComponentStyle?: StyleProp<ViewStyle>
    numColumns?: number
  }

  export interface SectionListProps<ItemT, SectionT> {
    sections?: readonly SectionT[]
    style?: StyleProp<ViewStyle>
    contentContainerStyle?: StyleProp<ViewStyle>
    ListHeaderComponentStyle?: StyleProp<ViewStyle>
    ListFooterComponentStyle?: StyleProp<ViewStyle>
    renderItem?: (info: { item: ItemT }) => unknown
  }

  export interface SwitchProps {
    style?: StyleProp<ViewStyle>
    value?: boolean
    disabled?: boolean
    trackColor?: { false?: string | null; true?: string | null }
    thumbColor?: string
  }

  export interface ActivityIndicatorProps {
    style?: StyleProp<ViewStyle>
    color?: string
  }
  /* === /rn-targets-states === */

  export interface TouchableOpacityProps {
    style?: StyleProp<ViewStyle>
    disabled?: boolean
    children?: unknown
  }

  export interface TouchableHighlightProps {
    style?: StyleProp<ViewStyle>
    disabled?: boolean
    underlayColor?: string
    children?: unknown
  }

  export interface TouchableWithoutFeedbackProps {
    disabled?: boolean
    children?: unknown
  }

  export interface TouchableNativeFeedbackProps extends TouchableWithoutFeedbackProps {}

  export interface RefreshControlProps {
    refreshing: boolean
    onRefresh?: () => void
    tintColor?: string
    style?: StyleProp<ViewStyle>
  }

  export interface ModalProps {
    visible?: boolean
    children?: unknown
  }
  /* === rn-js-api === */
  export const View: unknown
  export const Text: unknown
  export type HostComponent<T> = unknown
  export function codegenNativeComponent<Props extends object>(
    componentName: string,
    options?: Readonly<{
      interfaceOnly?: boolean
      paperComponentName?: string
      paperComponentNameDeprecated?: string
      excludedPlatforms?: ReadonlyArray<'iOS' | 'android'>
    }>,
  ): HostComponent<Props>
  export function findNodeHandle(componentOrHandle: unknown): number | null
  export const Appearance: {
    getColorScheme(): 'light' | 'dark' | null | undefined
    setColorScheme?(scheme: 'light' | 'dark' | 'unspecified' | 'auto' | null | undefined): void
    addChangeListener(listener: (preferences: { colorScheme?: 'light' | 'dark' | null }) => void): {
      remove(): void
    }
  }
  export const Dimensions: {
    get(dim: 'window' | 'screen'): { width: number; height: number; scale: number; fontScale: number }
    addEventListener(
      type: 'change',
      handler: (dims: {
        window: { width: number; height: number; scale: number; fontScale: number }
        screen: { width: number; height: number; scale: number; fontScale: number }
      }) => void,
    ): { remove(): void }
  }
  export const I18nManager: {
    readonly isRTL: boolean
  }
  export const AccessibilityInfo: {
    isReduceMotionEnabled(): Promise<boolean>
    addEventListener(eventName: 'reduceMotionChanged', handler: (enabled: boolean) => void): {
      remove(): void
    }
  }
  /* === /rn-js-api === */
}
