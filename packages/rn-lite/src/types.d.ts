import type {} from 'react-native'

declare module 'react-native' {
  interface NucRnLiteTransitionEvent {
    readonly propertyName: string
    readonly elapsedTime: number
  }

  interface NucRnLiteAnimationEvent {
    readonly animationName: string
    readonly elapsedTime: number
  }

  interface NucRnLiteComponentProps {
    className?: string
    dir?: 'ltr' | 'rtl' | 'auto'
    inert?: boolean
    onTransitionRun?: (event: NucRnLiteTransitionEvent) => void
    onTransitionStart?: (event: NucRnLiteTransitionEvent) => void
    onTransitionEnd?: (event: NucRnLiteTransitionEvent) => void
    onTransitionCancel?: (event: NucRnLiteTransitionEvent) => void
    onAnimationStart?: (event: NucRnLiteAnimationEvent) => void
    onAnimationIteration?: (event: NucRnLiteAnimationEvent) => void
    onAnimationEnd?: (event: NucRnLiteAnimationEvent) => void
    onAnimationCancel?: (event: NucRnLiteAnimationEvent) => void
    [key: `data-${string}`]: string | number | boolean | null | undefined
  }

  interface NucRnLiteStyleVars {
    [name: `--${string}`]: string | number | null | undefined
  }

  interface ViewProps extends NucRnLiteComponentProps {}
  interface TextProps extends NucRnLiteComponentProps {}
  interface ImageProps extends NucRnLiteComponentProps {}
  interface ImageBackgroundProps extends NucRnLiteComponentProps {
    imageClassName?: string
  }
  interface SafeAreaViewProps extends NucRnLiteComponentProps {}
  interface KeyboardAvoidingViewProps extends NucRnLiteComponentProps {
    contentContainerClassName?: string
  }
  interface TextInputProps extends NucRnLiteComponentProps {}
  interface PressableProps extends NucRnLiteComponentProps {}
  interface ScrollViewProps extends NucRnLiteComponentProps {
    contentContainerClassName?: string
  }
  interface VirtualizedListProps<ItemT> extends NucRnLiteComponentProps {
    contentContainerClassName?: string
    ListHeaderComponentClassName?: string
    ListFooterComponentClassName?: string
  }
  interface FlatListProps<ItemT> extends NucRnLiteComponentProps {
    contentContainerClassName?: string
    columnWrapperClassName?: string
    ListHeaderComponentClassName?: string
    ListFooterComponentClassName?: string
  }
  interface SectionListProps<ItemT, SectionT> extends NucRnLiteComponentProps {
    contentContainerClassName?: string
    ListHeaderComponentClassName?: string
    ListFooterComponentClassName?: string
  }
  interface SwitchProps extends NucRnLiteComponentProps {}
  interface ActivityIndicatorProps extends NucRnLiteComponentProps {}
  interface TouchableOpacityProps extends NucRnLiteComponentProps {}
  interface TouchableHighlightProps extends NucRnLiteComponentProps {}
  interface TouchableWithoutFeedbackProps extends NucRnLiteComponentProps {}
  interface RefreshControlProps extends NucRnLiteComponentProps {}
  interface ModalProps extends NucRnLiteComponentProps {}

  interface ViewStyle extends NucRnLiteStyleVars {}
  interface TextStyle extends NucRnLiteStyleVars {}
  interface ImageStyle extends NucRnLiteStyleVars {}
}
