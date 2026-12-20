// Every prop of NitroUI's components, and what nucss's component of the same name does with it.
//
// nucss's prop types are derived from NitroUI's, and the setters behind them are nucss's own (NitroUI exports only
// the shared ones). So a prop NitroUI adds type-checks on nucss's component and nothing applies it. These tables
// list NitroUI's props by name: a prop NitroUI adds or removes is a type error here (`tsc -p packages/nitro-ui/test`),
// and `props.test.ts` checks every row against the setters nucss registers. docs/COMPONENTS.md says the same to an
// app's author: change it with a row.
import type {
  ImageProps as NitroImageProps,
  ImageStyleProps as NitroImageStyle,
  ListProps as NitroListProps,
  MaskedViewProps as NitroMaskedViewProps,
  RefreshControl as NitroRefreshControl,
  ScrollViewContentProps as NitroScrollViewContentProps,
  ScrollViewProps as NitroScrollViewProps,
  SharedStyleProps as NitroSharedStyle,
  StyleProps as NitroViewStyle,
  TextInputProps as NitroTextInputProps,
  TextInputRef as NitroTextInputRef,
  TextProps as NitroTextProps,
  ViewProps as NitroViewProps,
  ViewRef as NitroViewRef,
} from 'nitro-ui-renderer'
import type {
  ImageView as ImageViewHybrid,
  Label as LabelHybrid,
  ScrollView as ScrollViewHybrid,
  View as ViewHybrid,
} from 'nitro-ui-renderer/hybrids'
import type { AriaRole, ComponentProps } from 'react'
import type { CssRichText } from '../src/CssRichText.nitro'
import type { CssView } from '../src/CssView.nitro'
import type { Dir, Image, ImageProps, ScrollView, ScrollViewProps, Text, TextInput, TextProps, View, ViewProps } from '../src/index'

/** What nucss's component does with a prop of NitroUI's. */
export type Handling =
  /** A setter of nucss's host applies it to NitroUI's native view. */
  | 'setter'
  /** nucss's component applies it itself, before the host sees it. */
  | 'component'
  /** NitroUI's own component applies it: nucss's wraps it. */
  | 'nitro'
  /** Not applied, and not in nucss's prop type. The text is the reason. */
  | `left out: ${string}`

/** The keys of every member of a union (`keyof` alone gives only the shared ones). */
type Keys<T> = T extends unknown ? keyof T & string : never
type Table<K extends string> = Record<K, Handling>
/** A component's props: NitroUI's prop type and the `ref` a host component takes; React's own `key` is no prop. */
type Host<T> = Exclude<Keys<T>, 'key'> | 'ref'

export const view = {
  layout: 'setter',
  style: 'setter',
  gestureRecognizers: 'setter',
  isUserInteractionEnabled: 'setter',
  children: 'component',
  ref: 'component',
} satisfies Table<Host<NitroViewProps>>

/** The `style` prop of every component. */
const sharedStyle = {
  opacity: 'setter',
  cornerRadius: 'setter',
  maskedCorners: 'setter',
  cornerCurve: 'setter',
  translateX: 'setter',
  translateY: 'setter',
  translateZ: 'setter',
  scale: 'setter',
  scaleX: 'setter',
  scaleY: 'setter',
  rotate: 'setter',
  borderColor: 'setter',
  background: 'setter',
} satisfies Table<Keys<NitroSharedStyle>>

export const viewStyle = {
  ...sharedStyle,
  boxShadow: 'setter',
  androidBoxShadowRenderer:
    "left out: it picks one of the two shadow renderers of NitroUI's container; nucss's View draws its shadows itself, one way",
} satisfies Table<Keys<NitroViewStyle>>

export const text = {
  layout: 'setter',
  style: 'setter',
  gestureRecognizers: 'setter',
  isUserInteractionEnabled: 'setter',
  // Strings and nested texts: the component makes the label's `text`, or a rich text's `content` and runs.
  children: 'component',
  text: 'component',
  color: 'setter',
  fontSize: 'setter',
  fontWeight: 'setter',
  font: 'setter',
  textAlign: 'setter',
  lineHeight: 'setter',
  numberOfLines: 'setter',
  ellipsizeMode: 'setter',
  iosRenderer:
    "left out: the Core Text renderer draws its line from the label's own props, so no CSS text style reaches it; NitroUI's own Text has it",
  ref: 'component',
} satisfies Table<Host<NitroTextProps>>

export const scrollView = {
  layout: 'setter',
  style: 'setter',
  gestureRecognizers: 'setter',
  isUserInteractionEnabled: 'setter',
  // Wrapped in NitroUI's `ScrollViewContent` by the component.
  children: 'component',
  ref: 'component',
  onScroll: 'setter',
  showsVerticalScrollIndicator: 'setter',
  showsHorizontalScrollIndicator: 'setter',
  contentInsetAdjustmentBehavior: 'setter',
  isNestedScrollingEnabled: 'setter',
} satisfies Table<Host<NitroScrollViewProps>>

export const image = {
  layout: 'setter',
  style: 'setter',
  gestureRecognizers: 'setter',
  isUserInteractionEnabled: 'setter',
  image: 'setter',
  resizeMode: 'setter',
  decodeSize: 'setter',
  androidEnableHardwareBitmap: 'setter',
  recyclingKey: 'setter',
  ref: 'component',
} satisfies Table<Host<NitroImageProps>>

export const imageStyle = {
  ...sharedStyle,
  filter: 'setter',
  tintColor: 'setter',
} satisfies Table<Keys<NitroImageStyle>>

/** nucss's `TextInput` wraps NitroUI's component, which applies its own props. */
export const textInput = {
  layout: 'nitro',
  style: 'nitro',
  gestureRecognizers: 'nitro',
  isUserInteractionEnabled: 'nitro',
  ref: 'nitro',
  multiline: 'nitro',
  placeholder: 'nitro',
  onTextChanged: 'nitro',
  onSelectionChanged: 'nitro',
  defaultValue: 'nitro',
  onBeforeTextChange: 'nitro',
} satisfies Table<Host<NitroTextInputProps>>

// NitroUI's components that nucss has no component for (docs/COMPONENTS.md lists their props for an author who
// styles around them): a new prop is a new line there.
type Listed<K extends string> = Record<K, true>

export const scrollViewContent = {
  layout: true,
  style: true,
  gestureRecognizers: true,
  isUserInteractionEnabled: true,
  children: true,
} satisfies Listed<Keys<NitroScrollViewContentProps>>

export const list = {
  layout: true,
  style: true,
  gestureRecognizers: true,
  isUserInteractionEnabled: true,
  dataSource: true,
  anchorItem: true,
  renderers: true,
  horizontal: true,
  estimatedItemSize: true,
  contentPadding: true,
  onScroll: true,
  refreshControl: true,
  showsVerticalScrollIndicator: true,
  showsHorizontalScrollIndicator: true,
} satisfies Listed<Keys<NitroListProps<Record<string, unknown>>>>

export const maskedView = {
  layout: true,
  style: true,
  gestureRecognizers: true,
  isUserInteractionEnabled: true,
  children: true,
  maskElement: true,
} satisfies Listed<Keys<NitroMaskedViewProps>>

export const refreshControl = {
  onRefresh: true,
  refreshing: true,
  progressViewOffset: true,
  tintColor: true,
} satisfies Listed<Keys<NitroRefreshControl>>

// What a ref gives: the members NitroUI's native classes have beyond a view's.
type Own<T> = Exclude<keyof T, keyof ViewHybrid> & string

export const labelMembers = {
  text: true,
  color: true,
  fontSize: true,
  fontWeight: true,
  font: true,
  lineHeight: true,
  textAlign: true,
  numberOfLines: true,
  ellipsizeMode: true,
  iosRenderer: true,
  lineCount: true,
} satisfies Listed<Own<LabelHybrid>>

export const scrollViewMembers = {
  panGestureRecognizer: true,
  setOnScroll: true,
  showsVerticalScrollIndicator: true,
  showsHorizontalScrollIndicator: true,
  contentInsetAdjustmentBehavior: true,
  isNestedScrollingEnabled: true,
} satisfies Listed<Own<ScrollViewHybrid>>

export const imageViewMembers = {
  setDropShadows: true,
  setTintColor: true,
  image: true,
  resizeMode: true,
  decodeSize: true,
  androidEnableHardwareBitmap: true,
  recyclingKey: true,
} satisfies Listed<Own<ImageViewHybrid>>

export const textInputMembers = {
  multiline: true,
  text: true,
  selectedTextRange: true,
  markedTextRange: true,
  placeholder: true,
  isFocused: true,
  setText: true,
  setOnBeforeTextChange: true,
  focus: true,
  blur: true,
  addOnTextChangedListener: true,
  addOnSelectionChangedListener: true,
  addOnLayoutInvalidatedListener: true,
} satisfies Listed<Own<NitroTextInputRef>>

export const containerMembers = {
  setBackgroundGradient: true,
  setBoxShadows: true,
} satisfies Listed<Own<NitroViewRef>>

// ---------------------------------------------------------------------------------------------------------------
// nucss's own prop types against the tables.

type Equal<A, B> = (<T>() => T extends A ? 1 : 2) extends <T>() => T extends B ? 1 : 2 ? true : false
type Expect<T extends true> = T
/** The rows of a table with one handling. */
type Rows<T, H> = { [K in keyof T]: T[K] extends H ? K : never }[keyof T]
type LeftOut<T> = Rows<T, `left out: ${string}`>
/** A prop type has every row of its table except the ones left out, and none of those. */
type Follows<Props, T> = [Exclude<keyof T, LeftOut<T>>] extends [keyof Props]
  ? [LeftOut<T> & keyof Props] extends [never]
    ? true
    : { accepts: LeftOut<T> & keyof Props }
  : { lacks: Exclude<Exclude<keyof T, LeftOut<T>>, keyof Props> }

export type Checks = [
  // `ComponentProps`: what JSX accepts, a host component's `ref` included.
  Expect<Follows<ComponentProps<typeof View>, typeof view>>,
  Expect<Follows<NonNullable<ViewProps['style']>, typeof viewStyle>>,
  Expect<Follows<ComponentProps<typeof Text>, typeof text>>,
  Expect<Follows<NonNullable<TextProps['style']>, typeof sharedStyle>>,
  Expect<Follows<ComponentProps<typeof ScrollView>, typeof scrollView>>,
  Expect<Follows<NonNullable<ScrollViewProps['style']>, typeof sharedStyle>>,
  Expect<Follows<ComponentProps<typeof Image>, typeof image>>,
  Expect<Follows<NonNullable<ImageProps['style']>, typeof imageStyle>>,
  Expect<Follows<ComponentProps<typeof TextInput>, typeof textInput>>,
  // The view behind nucss's `View` has every member of NitroUI's container.
  Expect<Equal<Exclude<keyof NitroViewRef, keyof CssView>, never>>,
  // The label behind a `Text` with nested texts has every member of NitroUI's label but these.
  Expect<Equal<Exclude<keyof LabelHybrid, keyof CssRichText>, 'text' | 'iosRenderer'>>,
  // Every nucss component accepts `role?: AriaRole` and `dir?: Dir`.
  Expect<Equal<ComponentProps<typeof View>['role'], AriaRole | undefined>>,
  Expect<Equal<ComponentProps<typeof Text>['role'], AriaRole | undefined>>,
  Expect<Equal<ComponentProps<typeof ScrollView>['role'], AriaRole | undefined>>,
  Expect<Equal<ComponentProps<typeof Image>['role'], AriaRole | undefined>>,
  Expect<Equal<ComponentProps<typeof TextInput>['role'], AriaRole | undefined>>,
  Expect<Equal<ComponentProps<typeof View>['dir'], Dir | undefined>>,
  Expect<Equal<ComponentProps<typeof Text>['dir'], Dir | undefined>>,
  Expect<Equal<ComponentProps<typeof ScrollView>['dir'], Dir | undefined>>,
  Expect<Equal<ComponentProps<typeof Image>['dir'], Dir | undefined>>,
  Expect<Equal<ComponentProps<typeof TextInput>['dir'], Dir | undefined>>,
]
