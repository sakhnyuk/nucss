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
  interface TextInputProps extends NucRnLiteComponentProps {}
  interface PressableProps extends NucRnLiteComponentProps {}
  interface ScrollViewProps extends NucRnLiteComponentProps {
    contentContainerClassName?: string
  }
  interface FlatListProps<ItemT> extends NucRnLiteComponentProps {
    contentContainerClassName?: string
    columnWrapperClassName?: string
  }
  interface SectionListProps<ItemT, SectionT> extends NucRnLiteComponentProps {
    contentContainerClassName?: string
  }
  interface SwitchProps extends NucRnLiteComponentProps {}
  interface ActivityIndicatorProps extends NucRnLiteComponentProps {}
  interface TouchableOpacityProps extends NucRnLiteComponentProps {}
  interface ModalProps extends NucRnLiteComponentProps {}

  interface ViewStyle extends NucRnLiteStyleVars {}
  interface TextStyle extends NucRnLiteStyleVars {}
  interface ImageStyle extends NucRnLiteStyleVars {}
}
