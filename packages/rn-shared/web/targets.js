// Web target detection and `react-native-web` prop adaptation (`$$css` / `dataSet`).
// Pure ESM JavaScript with zero static dependency on `react-native` or `react-native-web`.
//
// Adapts `className` (plus `contentContainerClassName` / `columnWrapperClassName` /
// `imageClassName` / `ListHeaderComponentClassName` / `ListFooterComponentClassName`) and `data-*`
// ONLY for real `react-native-web` host components and components explicitly registered via
// `registerCssTarget(Component)` on Web. Intrinsic DOM strings, `Fragment`, `<CSSScope>`, and
// ordinary user React/DOM components pass through untouched with zero allocations.

const REACT_FORWARD_REF_TYPE = Symbol.for('react.forward_ref')
const REACT_MEMO_TYPE = Symbol.for('react.memo')

const registeredWebTargets = new WeakSet()
const detectedRnwCache = new WeakMap()

function readFnSource(fn) {
  try {
    return Function.prototype.toString.call(fn)
  } catch {
    return ''
  }
}

function detectRnwHostComponent(type) {
  if (typeof type === 'function') {
    const proto = type.prototype
    if (proto && proto.isReactComponent) {
      // FlatList, SectionList, VirtualizedList
      if (
        typeof proto.getScrollResponder === 'function' &&
        (typeof proto.scrollToEnd === 'function' || typeof proto.scrollToLocation === 'function')
      ) {
        return true
      }
      // KeyboardAvoidingView
      if (
        typeof proto.relativeKeyboardHeight === 'function' &&
        typeof proto.onKeyboardChange === 'function'
      ) {
        return true
      }
      // RefreshControl (class component fallback)
      const classSrc = readFnSource(type)
      if (
        classSrc.includes('progressViewOffset') &&
        classSrc.includes('progressBackgroundColor')
      ) {
        return true
      }
      // RNW AnimatedComponent class (`Animated(View)`, `Animated(ScrollView)`, etc.)
      if (
        typeof type.displayName === 'string' &&
        type.displayName.startsWith('Animated(') &&
        (typeof proto.setNativeProps === 'function' || classSrc.includes('AnimatedProps'))
      ) {
        return true
      }
      return false
    }
    // RNW RefreshControl is a plain function component (not forwardRef, no displayName).
    const fnSrc = readFnSource(type)
    return fnSrc.includes('progressViewOffset') && fnSrc.includes('progressBackgroundColor')
  }

  if (typeof type !== 'object' || type === null) return false

  if (type.$$typeof === REACT_FORWARD_REF_TYPE) {
    const render = type.render
    if (typeof render !== 'function') return false
    const name = type.displayName

    if (name === 'Image') {
      return typeof type.getSize === 'function' && typeof type.prefetch === 'function'
    }
    if (name === 'TextInput') {
      if (type.State != null) return true
      const src = readFnSource(render)
      return src.includes('onStartShouldSetResponder') || src.includes('autoCapitalize')
    }
    if (name === 'View' || name === 'Text') {
      const src = readFnSource(render)
      return (
        src.includes('onStartShouldSetResponder') ||
        src.includes('onMoveShouldSetResponder') ||
        src.includes('hrefAttrs')
      )
    }
    if (name === 'ScrollView') {
      return readFnSource(render).includes('forwardedRef')
    }
    if (name === 'ImageBackground') {
      return readFnSource(render).includes('imageStyle')
    }
    if (name === 'Switch') {
      const src = readFnSource(render)
      return src.includes('activeThumbColor') || src.includes('trackColor')
    }
    if (name === 'ActivityIndicator') {
      const src = readFnSource(render)
      return src.includes('hidesWhenStopped') || src.includes('animating')
    }
    if (name === 'SafeAreaView') {
      const src = readFnSource(render)
      return src.includes('.root') && src.includes('style')
    }
    if (name === 'RefreshControl') {
      const src = readFnSource(render)
      return src.includes('progressViewOffset') && src.includes('progressBackgroundColor')
    }
    // RNW Modal is a forwardRef component without a displayName.
    if (name === undefined) {
      const src = readFnSource(render)
      return src.includes('animationType') && src.includes('onRequestClose')
    }
    // RNW Animated.* components (`Animated(View)`, `Animated(ScrollView)`, `Animated(Image)`, etc.)
    const animatedName = typeof name === 'string' ? name : render.displayName
    if (typeof animatedName === 'string' && animatedName.startsWith('Animated(')) {
      const src = readFnSource(render)
      return (
        src.includes('AnimatedProps') ||
        src.includes('_propsAnimated') ||
        src.includes('setNativeProps') ||
        src.includes('AnimatedComponent')
      )
    }
    return false
  }

  if (type.$$typeof === REACT_MEMO_TYPE) {
    const name = type.displayName
    if (
      name !== 'Pressable' &&
      name !== 'TouchableOpacity' &&
      name !== 'TouchableHighlight' &&
      name !== 'TouchableWithoutFeedback'
    ) {
      return false
    }
    const inner = type.type
    const fn =
      typeof inner === 'function'
        ? inner
        : typeof inner?.render === 'function'
          ? inner.render
          : undefined
    if (typeof fn !== 'function') return false
    const src = readFnSource(fn)
    if (name === 'Pressable') {
      return src.includes('delayLongPress') || src.includes('unstable_pressDelay')
    }
    if (name === 'TouchableOpacity') {
      return src.includes('activeOpacity') && src.includes('delayLongPress')
    }
    if (name === 'TouchableHighlight') {
      return src.includes('underlayColor') && src.includes('delayLongPress')
    }
    // TouchableWithoutFeedback
    return src.includes('delayPressIn') && src.includes('rejectResponderTermination')
  }

  return false
}

/**
 * Registers a React component (or list of components) as a `react-native-web` CSS target so the
 * Web JSX runtime and `withCss()` adapt `className` / `data-*` into `$$css` / `dataSet`.
 * Non-component entries (such as native Fabric view name strings) are ignored safely.
 */
export function registerWebCssTarget(componentOrComponents) {
  if (componentOrComponents == null) return
  if (Array.isArray(componentOrComponents)) {
    for (const item of componentOrComponents) {
      if (item !== null && (typeof item === 'function' || typeof item === 'object')) {
        registeredWebTargets.add(item)
      }
    }
    return
  }
  if (typeof componentOrComponents === 'function' || typeof componentOrComponents === 'object') {
    registeredWebTargets.add(componentOrComponents)
  }
}

/** Returns `true` if `type` is a registered Web CSS target or detected `react-native-web` host component. */
export function isWebCssTarget(type) {
  if (type === null || type === undefined) return false
  const kind = typeof type
  if (kind !== 'function' && kind !== 'object') return false
  if (registeredWebTargets.has(type)) return true
  const cached = detectedRnwCache.get(type)
  if (cached !== undefined) return cached
  const detected = detectRnwHostComponent(type)
  detectedRnwCache.set(type, detected)
  return detected
}

/**
 * Builds a `react-native-web` `{ $$css: true, ... }` style object from a whitespace-separated
 * class list. Keys are namespaced (`$$nuc:<token>`) so `styleq` property deduplication and
 * `StyleSheet.flatten()` (used by RNW `Image`, `ImageBackground`, `Switch`, `ScrollView`) never
 * collide with real CSS / React Native style properties such as `filter`, `flex`, or `width`.
 */
export function buildRnwCssStyle(className) {
  const trimmed = className.trim()
  if (trimmed.length === 0) return undefined
  const out = { $$css: true }
  let count = 0
  for (const token of trimmed.split(/\s+/)) {
    if (
      token.length === 0 ||
      token === '$$css' ||
      token === '__proto__' ||
      token === 'constructor' ||
      token === 'prototype'
    ) {
      continue
    }
    out[`$$nuc:${token}`] = token
    count += 1
  }
  return count > 0 ? out : undefined
}

export function prependCssStyle(className, existingStyle) {
  const cssStyle = buildRnwCssStyle(className)
  if (cssStyle === undefined) return existingStyle
  if (existingStyle === undefined || existingStyle === null || existingStyle === false) {
    return cssStyle
  }
  if (typeof existingStyle === 'function') {
    return (state) => [cssStyle, existingStyle(state)]
  }
  return Array.isArray(existingStyle) ? [cssStyle, ...existingStyle] : [cssStyle, existingStyle]
}

/**
 * Adapts `className`, `contentContainerClassName`, `columnWrapperClassName`, `imageClassName`,
 * `ListHeaderComponentClassName`, `ListFooterComponentClassName`, and `data-*` props for
 * `react-native-web` host components and explicitly registered Web CSS targets.
 * Returns `props` untouched for DOM strings, `Fragment`, `<CSSScope>`, and ordinary user components.
 */
export function adaptWebTargetProps(type, props) {
  if (
    props === null ||
    props === undefined ||
    typeof props !== 'object' ||
    !isWebCssTarget(type)
  ) {
    return props
  }

  const hasClassName = typeof props.className === 'string' && props.className.trim().length > 0
  const hasContentClassKey = 'contentContainerClassName' in props
  const hasContentClass =
    hasContentClassKey &&
    typeof props.contentContainerClassName === 'string' &&
    props.contentContainerClassName.trim().length > 0
  const hasColumnClassKey = 'columnWrapperClassName' in props
  const hasColumnClass =
    hasColumnClassKey &&
    typeof props.columnWrapperClassName === 'string' &&
    props.columnWrapperClassName.trim().length > 0
  const hasImageClassKey = 'imageClassName' in props
  const hasImageClass =
    hasImageClassKey &&
    typeof props.imageClassName === 'string' &&
    props.imageClassName.trim().length > 0
  const hasListHeaderClassKey = 'ListHeaderComponentClassName' in props
  const hasListHeaderClass =
    hasListHeaderClassKey &&
    typeof props.ListHeaderComponentClassName === 'string' &&
    props.ListHeaderComponentClassName.trim().length > 0
  const hasListFooterClassKey = 'ListFooterComponentClassName' in props
  const hasListFooterClass =
    hasListFooterClassKey &&
    typeof props.ListFooterComponentClassName === 'string' &&
    props.ListFooterComponentClassName.trim().length > 0

  let dataMap
  for (const key in props) {
    if (key.length > 5 && key.startsWith('data-')) {
      const value = props[key]
      if (value !== undefined && value !== null) {
        if (dataMap === undefined) dataMap = {}
        const camel = key.slice(5).replace(/-([a-z])/g, (_, ch) => ch.toUpperCase())
        dataMap[camel] = value
      }
    }
  }

  if (
    !hasClassName &&
    !hasContentClassKey &&
    !hasColumnClassKey &&
    !hasImageClassKey &&
    !hasListHeaderClassKey &&
    !hasListFooterClassKey &&
    dataMap === undefined
  ) {
    return props
  }

  const next = { ...props }
  if (hasClassName) {
    next.style = prependCssStyle(props.className, props.style)
  }
  if (hasContentClassKey) {
    delete next.contentContainerClassName
    if (hasContentClass) {
      next.contentContainerStyle = prependCssStyle(
        props.contentContainerClassName,
        props.contentContainerStyle,
      )
    }
  }
  if (hasColumnClassKey) {
    delete next.columnWrapperClassName
    if (hasColumnClass) {
      next.columnWrapperStyle = prependCssStyle(
        props.columnWrapperClassName,
        props.columnWrapperStyle,
      )
    }
  }
  if (hasImageClassKey) {
    delete next.imageClassName
    if (hasImageClass) {
      next.imageStyle = prependCssStyle(props.imageClassName, props.imageStyle)
    }
  }
  if (hasListHeaderClassKey) {
    delete next.ListHeaderComponentClassName
    if (hasListHeaderClass) {
      next.ListHeaderComponentStyle = prependCssStyle(
        props.ListHeaderComponentClassName,
        props.ListHeaderComponentStyle,
      )
    }
  }
  if (hasListFooterClassKey) {
    delete next.ListFooterComponentClassName
    if (hasListFooterClass) {
      next.ListFooterComponentStyle = prependCssStyle(
        props.ListFooterComponentClassName,
        props.ListFooterComponentStyle,
      )
    }
  }
  if (dataMap !== undefined) {
    next.dataSet =
      props.dataSet && typeof props.dataSet === 'object'
        ? { ...props.dataSet, ...dataMap }
        : dataMap
  }
  return next
}
