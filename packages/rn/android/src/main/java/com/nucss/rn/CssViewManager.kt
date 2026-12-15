package com.nucss.rn

import android.graphics.Color
import android.view.View
import com.facebook.react.R
import com.facebook.react.bridge.ColorPropConverter
import com.facebook.react.bridge.Dynamic
import com.facebook.react.bridge.ReadableArray
import com.facebook.react.bridge.ReadableMap
import com.facebook.react.bridge.ReadableType
import com.facebook.react.module.annotations.ReactModule
import com.facebook.react.uimanager.BackgroundStyleApplicator
import com.facebook.react.uimanager.LengthPercentage
import com.facebook.react.uimanager.LengthPercentageType
import com.facebook.react.uimanager.ReactStylesDiffMap
import com.facebook.react.uimanager.StateWrapper
import com.facebook.react.uimanager.ThemedReactContext
import com.facebook.react.uimanager.UIManagerHelper
import com.facebook.react.uimanager.ViewProps
import com.facebook.react.uimanager.style.BorderRadiusProp
import com.facebook.react.uimanager.style.BorderStyle
import com.facebook.react.uimanager.style.BoxShadow
import com.facebook.react.uimanager.style.LogicalEdge
import com.facebook.react.views.view.ReactViewGroup
import com.facebook.react.views.view.ReactViewManager
import com.nucss.paint.CssPaint

/**
 * Android Fabric ViewManager for `@nucss/rn` `<CssView>` (`NucCssView`).
 *
 * Subclasses [ReactViewManager] so every standard React Native `<View>` prop, accessibility
 * attribute, pointer/responder event, and command (`hotspotUpdate`, `setPressed`, `focus`, `blur`)
 * works identically to stock `<View>`, while routing visual props into `CssPaint`'s `InlineCascade`
 * whenever CSS paint is active on the view.
 */
@ReactModule(name = CssViewManager.REACT_CLASS)
class CssViewManager : ReactViewManager() {

  // UI-thread-only scope tracking `ViewManager.createViewInstance` so `updateState` distinguishes
  // real view creation from subsequent `UpdateStateMountItem` calls (which pass non-null `props`).
  private val createScope = CssViewCreateScope()

  override fun getName(): String = REACT_CLASS

  override fun createViewInstance(
    reactTag: Int,
    reactContext: ThemedReactContext,
    initialProps: ReactStylesDiffMap?,
    stateWrapper: StateWrapper?,
  ): ReactViewGroup = createScope.runCreateView {
    // When `stateWrapper == null` (lazy `CssViewState` for `YogaPassthrough + NativePaint` views),
    // `ViewManager.createViewInstance` skips `updateState`, leaving `createdWithCommittedProps`
    // false so any preallocated view with inline visuals still receives its `NucPreallocPatcher`
    // delta safely; pure `className` views start with `FormsView == false` and are never preallocated.
    super.createViewInstance(reactTag, reactContext, initialProps, stateWrapper).also { view ->
      if (stateWrapper == null && view is CssViewGroup) {
        view.createdWithCommittedProps = false
      }
    }
  }

  override fun createViewInstance(context: ThemedReactContext): ReactViewGroup {
    return CssViewGroup(context).also { view ->
      view.ownerManager = this
    }
  }

  internal fun detachBaseLayoutListener(view: CssViewGroup) {
    view.removeOnLayoutChangeListener(this)
  }

  internal fun clearSuperNativeBackground(view: CssViewGroup) {
    super.setNativeBackground(view, null)
  }

  internal fun clearSuperNativeForeground(view: CssViewGroup) {
    super.setNativeForeground(view, null)
  }

  /**
   * Pre-inspects `props` to distinguish explicit `'transparent'` (`0`) / explicit `1f` from `null`
   * (prop removed) before `BaseViewManager`'s primitive `@ReactProp` defaults flatten them.
   *
   * Skips completely while `!cssView.hasCssPaint` (`NativePaint` mode): zero `props.hasKey` lookups,
   * zero `CssInlinePropsState` allocations, and zero CSS-visual leakage into inline override state.
   */
  override fun updateProperties(viewToUpdate: ReactViewGroup, props: ReactStylesDiffMap) {
    val cssView = viewToUpdate as? CssViewGroup
    if (cssView == null || !shouldTrackInlineVisualProp(cssView.hasCssPaint)) {
      super.updateProperties(viewToUpdate, props)
      return
    }
    if (props.hasKey(ViewProps.BACKGROUND_COLOR)) {
      if (props.isNull(ViewProps.BACKGROUND_COLOR)) {
        cssView.inlinePropsOrNull?.let { ip ->
          ip.backgroundColorSet = false
          ip.backgroundColorArgb = 0
        }
      } else {
        val ip = cssView.inlineProps
        ip.backgroundColorSet = true
        ip.backgroundColorArgb = props.color(ViewProps.BACKGROUND_COLOR, cssView, Color.TRANSPARENT)
      }
      cssView.inlineVisualsDirty = true
    }
    if (props.hasKey(ViewProps.OPACITY)) {
      if (props.isNull(ViewProps.OPACITY)) {
        cssView.inlinePropsOrNull?.let { ip ->
          ip.opacitySet = false
          ip.opacity = 1f
        }
      } else {
        val ip = cssView.inlineProps
        ip.opacitySet = true
        ip.opacity = props.getFloat(ViewProps.OPACITY, 1f)
      }
      cssView.inlineVisualsDirty = true
    }
    if (props.hasKey(ViewProps.OUTLINE_WIDTH)) {
      cssView.inlineProps.outlineWidth =
        if (props.isNull(ViewProps.OUTLINE_WIDTH)) null else props.getFloat(ViewProps.OUTLINE_WIDTH, 0f)
      cssView.inlineVisualsDirty = true
    }
    if (props.hasKey(ViewProps.OUTLINE_OFFSET)) {
      cssView.inlineProps.outlineOffset =
        if (props.isNull(ViewProps.OUTLINE_OFFSET)) null else props.getFloat(ViewProps.OUTLINE_OFFSET, 0f)
      cssView.inlineVisualsDirty = true
    }
    if (props.hasKey(ViewProps.ELEVATION)) {
      cssView.inlineProps.elevation =
        if (props.isNull(ViewProps.ELEVATION)) null else props.getFloat(ViewProps.ELEVATION, 0f)
    }
    if (props.hasKey(ViewProps.SHADOW_COLOR)) {
      cssView.inlineProps.shadowColorArgb =
        if (props.isNull(ViewProps.SHADOW_COLOR)) {
          null
        } else {
          props.color(ViewProps.SHADOW_COLOR, cssView, Color.BLACK)
        }
      cssView.needsHostReconcile = true
    }
    if (!cssView.needsHostReconcile &&
      (props.hasKey("renderToHardwareTextureAndroid") ||
        props.hasKey("needsOffscreenAlphaCompositing") ||
        props.hasKey("scaleX") ||
        props.hasKey("scaleY") ||
        props.hasKey("rotation") ||
        props.hasKey("translateX") ||
        props.hasKey("translateY"))
    ) {
      cssView.needsHostReconcile = true
    }
    super.updateProperties(viewToUpdate, props)
  }

  // --- Visual prop interception (single painter while `hasCssPaint == true`) ---

  override fun setBackgroundColor(view: ReactViewGroup, backgroundColor: Int) {
    val cssView = view as? CssViewGroup
    if (cssView != null && cssView.hasCssPaint) {
      // `backgroundColorSet` / `backgroundColorArgb` already captured with exact null distinction
      // in `updateProperties`; skip `BackgroundStyleApplicator` while `CssPaint` owns background.
      cssView.inlineVisualsDirty = true
      return
    }
    super.setBackgroundColor(view, backgroundColor)
  }

  override fun setOpacity(view: ReactViewGroup, opacity: Float) {
    val cssView = view as? CssViewGroup
    if (cssView != null && cssView.hasCssPaint) {
      cssView.inlineVisualsDirty = true
      return
    }
    super.setOpacity(view, opacity)
  }

  override fun setBorderWidth(view: ReactViewGroup, index: Int, width: Float) {
    val cssView = view as? CssViewGroup
    if (cssView != null && cssView.hasCssPaint) {
      val slot = borderWidthIndexToSlot(index)
      if (slot >= 0) {
        cssView.inlineProps.borderWidths[slot] = if (width.isNaN()) null else width
        cssView.inlineVisualsDirty = true
      }
      return
    }
    super.setBorderWidth(view, index, width)
  }

  override fun setBorderColor(view: ReactViewGroup, index: Int, color: Int?) {
    val cssView = view as? CssViewGroup
    if (cssView != null && cssView.hasCssPaint) {
      val slot = borderColorIndexToSlot(index)
      if (slot >= 0) {
        cssView.inlineProps.borderColors[slot] = color
        cssView.inlineVisualsDirty = true
      }
      return
    }
    super.setBorderColor(view, index, color)
  }

  override fun setBorderRadius(view: ReactViewGroup, index: Int, rawBorderRadius: Dynamic) {
    val cssView = view as? CssViewGroup
    if (cssView != null && cssView.hasCssPaint) {
      if (index in 0 until CssInlinePropsState.RADIUS_COUNT) {
        cssView.inlineProps.borderRadii[index] = parseInlineLength(rawBorderRadius)
        cssView.inlineVisualsDirty = true
      }
      return
    }
    super.setBorderRadius(view, index, rawBorderRadius)
  }

  override fun setBorderStyle(view: ReactViewGroup, borderStyle: String?) {
    val cssView = view as? CssViewGroup
    if (cssView != null && cssView.hasCssPaint) {
      cssView.inlineBorderStyleRaw = borderStyle
      cssView.inlineProps.borderStyleCode = CssInlinePropsState.parseBorderStyleCode(borderStyle)
      cssView.inlineVisualsDirty = true
      return
    }
    super.setBorderStyle(view, borderStyle)
  }

  override fun setBoxShadow(view: ReactViewGroup, shadows: ReadableArray?) {
    val cssView = view as? CssViewGroup
    if (cssView != null) {
      cssView.inlineBoxShadowRaw = shadows
      if (cssView.hasCssPaint) {
        cssView.inlineProps.boxShadows = parseInlineBoxShadows(shadows, view)
        cssView.inlineVisualsDirty = true
        return
      }
    }
    super.setBoxShadow(view, shadows)
  }

  override fun setOutlineWidth(view: ReactViewGroup, width: Float) {
    val cssView = view as? CssViewGroup
    if (cssView != null && cssView.hasCssPaint) {
      cssView.inlineVisualsDirty = true
      return
    }
    super.setOutlineWidth(view, width)
  }

  override fun setOutlineStyle(view: ReactViewGroup, outlineStyle: String?) {
    val cssView = view as? CssViewGroup
    if (cssView != null && cssView.hasCssPaint) {
      cssView.inlineOutlineStyleRaw = outlineStyle
      cssView.inlineProps.outlineStyleCode = CssInlinePropsState.parseOutlineStyleCode(outlineStyle)
      cssView.inlineVisualsDirty = true
      return
    }
    super.setOutlineStyle(view, outlineStyle)
  }

  override fun setOutlineColor(view: ReactViewGroup, color: Int?) {
    val cssView = view as? CssViewGroup
    if (cssView != null && cssView.hasCssPaint) {
      cssView.inlineProps.outlineColorArgb = color
      cssView.inlineVisualsDirty = true
      return
    }
    super.setOutlineColor(view, color)
  }

  override fun setOutlineOffset(view: ReactViewGroup, offset: Float) {
    val cssView = view as? CssViewGroup
    if (cssView != null && cssView.hasCssPaint) {
      cssView.inlineVisualsDirty = true
      return
    }
    super.setOutlineOffset(view, offset)
  }

  override fun setOverflow(view: ReactViewGroup, overflow: String?) {
    val cssView = view as? CssViewGroup
    if (cssView != null && cssView.hasCssPaint) {
      cssView.inlineOverflowRaw = overflow
      cssView.inlineProps.overflowCode = CssInlinePropsState.parseOverflowCode(overflow)
      cssView.inlineVisualsDirty = true
      return
    }
    super.setOverflow(view, overflow)
  }

  override fun setTransform(view: ReactViewGroup, matrix: ReadableArray?) {
    val cssView = view as? CssViewGroup
    if (cssView != null) {
      cssView.inlineTransformRaw = matrix
      if (cssView.hasCssPaint) {
        cssView.inlineProps.hasTransform = (matrix != null)
        cssView.inlineVisualsDirty = true
        return
      }
    }
    super.setTransform(view, matrix)
  }

  override fun setTransformOrigin(view: ReactViewGroup, transformOrigin: ReadableArray?) {
    val cssView = view as? CssViewGroup
    if (cssView != null) {
      cssView.inlineTransformOriginRaw = transformOrigin
      if (cssView.hasCssPaint) {
        cssView.inlineVisualsDirty = true
        return
      }
    }
    super.setTransformOrigin(view, transformOrigin)
  }

  override fun setFilter(view: ReactViewGroup, filter: ReadableArray?) {
    val cssView = view as? CssViewGroup
    if (cssView != null) {
      cssView.inlineFilterRaw = filter
      if (cssView.hasCssPaint) {
        cssView.inlineProps.filters = parseInlineFilters(filter)
        cssView.inlineVisualsDirty = true
        return
      }
    }
    super.setFilter(view, filter)
  }

  // The parent composites the whole child. Bypass our inline setter so a CSS value
  // cannot become its own baseline. Reset batches also visit views that never blended.
  internal fun applyPaintMixBlendMode(view: CssViewGroup, mode: String?) {
    if (mode == null && view.getTag(R.id.mix_blend_mode) == null) return
    super.setMixBlendMode(view, mode)
  }

  override fun setMixBlendMode(view: ReactViewGroup, mixBlendMode: String?) {
    val cssView = view as? CssViewGroup
    if (cssView != null && cssView.hasCssPaint) {
      cssView.inlineMixBlendModeRaw = mixBlendMode
      cssView.inlineProps.mixBlendModeCode = CssInlinePropsState.parseMixBlendModeCode(mixBlendMode)
      cssView.inlineVisualsDirty = true
      return
    }
    super.setMixBlendMode(view, mixBlendMode)
  }

  override fun setBackfaceVisibility(view: ReactViewGroup, backfaceVisibility: String) {
    val cssView = view as? CssViewGroup
    if (cssView != null && cssView.hasCssPaint) {
      cssView.inlineProps.backfaceVisible = (backfaceVisibility == "visible")
      return
    }
    super.setBackfaceVisibility(view, backfaceVisibility)
  }

  override fun setBackgroundImage(view: ReactViewGroup, backgroundImage: ReadableArray?) {
    val cssView = view as? CssViewGroup
    if (cssView != null) {
      cssView.inlineBackgroundImageRaw = backgroundImage
      if (cssView.hasCssPaint) return
    }
    super.setBackgroundImage(view, backgroundImage)
  }

  override fun setBackgroundSize(view: ReactViewGroup, backgroundSize: ReadableArray?) {
    val cssView = view as? CssViewGroup
    if (cssView != null) {
      cssView.inlineBackgroundSizeRaw = backgroundSize
      if (cssView.hasCssPaint) return
    }
    super.setBackgroundSize(view, backgroundSize)
  }

  override fun setBackgroundPosition(view: ReactViewGroup, backgroundPosition: ReadableArray?) {
    val cssView = view as? CssViewGroup
    if (cssView != null) {
      cssView.inlineBackgroundPositionRaw = backgroundPosition
      if (cssView.hasCssPaint) return
    }
    super.setBackgroundPosition(view, backgroundPosition)
  }

  override fun setBackgroundRepeat(view: ReactViewGroup, backgroundRepeat: ReadableArray?) {
    val cssView = view as? CssViewGroup
    if (cssView != null) {
      cssView.inlineBackgroundRepeatRaw = backgroundRepeat
      if (cssView.hasCssPaint) return
    }
    super.setBackgroundRepeat(view, backgroundRepeat)
  }

  override fun setNativeBackground(view: ReactViewGroup, background: ReadableMap?) {
    val cssView = view as? CssViewGroup
    if (cssView != null) {
      cssView.inlineNativeBackgroundRaw = background
      cssView.nativeFeedbackState.hasNativeBackground = (background != null)
      if (!cssView.nativeFeedbackState.shouldDelegateNativeBackgroundToSuper(cssView.hasCssPaint)) {
        cssView.syncNativeFeedbackInCssPaintMode()
        return
      }
    }
    super.setNativeBackground(view, background)
  }

  override fun setNativeForeground(view: ReactViewGroup, foreground: ReadableMap?) {
    val cssView = view as? CssViewGroup
    if (cssView != null) {
      cssView.inlineNativeForegroundRaw = foreground
      cssView.nativeFeedbackState.hasNativeForeground = (foreground != null)
      if (!cssView.nativeFeedbackState.shouldDelegateNativeForegroundToSuper(cssView.hasCssPaint)) {
        cssView.syncNativeFeedbackInCssPaintMode()
        return
      }
    }
    super.setNativeForeground(view, foreground)
  }

  override fun setElevation(view: ReactViewGroup, elevation: Float) {
    val cssView = view as? CssViewGroup
    if (cssView != null && cssView.hasCssPaint) return
    super.setElevation(view, elevation)
  }

  override fun setImportantForAccessibility(view: ReactViewGroup, importantForAccessibility: String?) {
    val cssView = view as? CssViewGroup
    if (cssView != null) {
      val mode = when (importantForAccessibility) {
        null, "auto" -> View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
        "yes" -> View.IMPORTANT_FOR_ACCESSIBILITY_YES
        "no" -> View.IMPORTANT_FOR_ACCESSIBILITY_NO
        "no-hide-descendants" -> View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
        else -> View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
      }
      cssView.setRnImportantForAccessibility(mode)
      return
    }
    super.setImportantForAccessibility(view, importantForAccessibility)
  }

  override fun onAfterUpdateTransaction(view: ReactViewGroup) {
    val cssView = view as? CssViewGroup
    if (cssView != null && cssView.hasCssPaint) {
      // Update accessibility only; skip `BaseViewManager`'s transform + filter `LayerEffectsHelper`
      // so RN never clobbers `CssPaint` transforms, `RenderEffect`, or `MaskDrawable` hardware layer.
      updateViewAccessibility(view)
      if (cssView.inlineVisualsDirty) {
        cssView.inlineVisualsDirty = false
        cssView.syncInlineVisualsToCssPaint()
      }
      if (cssView.needsHostReconcile) {
        cssView.needsHostReconcile = false
        CssPaint.reconcileHostView(cssView)
      }
      return
    }
    super.onAfterUpdateTransaction(view)
  }

  // --- Zero-copy `CssViewState` delivery ---

  override fun updateState(
    view: ReactViewGroup,
    props: ReactStylesDiffMap?,
    stateWrapper: StateWrapper?,
  ): Any? {
    val cssView = view as? CssViewGroup
    if (cssView != null) {
      if (stateWrapper != null) {
        val surfaceId =
          (view.context as? ThemedReactContext)?.surfaceId ?: UIManagerHelper.getSurfaceId(view)
        val initialized = NucRnNativeRuntime.syncCssViewState(
          stateWrapper,
          cssView,
          surfaceId,
          view.id,
          cssView.hasCssPaint,
          cssView.lastPaintRev,
          cssView.lastMotionRev,
        )
        if (createScope.inCreateView) {
          cssView.createdWithCommittedProps = createScope.computeCreatedWithCommittedProps(
            hasInitialProps = (props != null),
            stateInitialized = initialized,
          )
        }
      } else {
        handleNullCssViewState(
          inCreateView = createScope.inCreateView,
          hasCssPaint = cssView.hasCssPaint,
          clearCreatedWithCommittedProps = { cssView.createdWithCommittedProps = false },
          resetCssPaint = { cssView.onNativePaintState(0L, null, null) },
          resetRevisions = {
            cssView.lastPaintRev = 0L
            cssView.lastMotionRev = 0L
          },
        )
      }
    }
    return null
  }

  // --- Lifecycle & recycling ---

  override fun onDropViewInstance(view: ReactViewGroup) {
    if (view is CssViewGroup) {
      view.resetForRecycle()
    }
    super.onDropViewInstance(view)
  }

  override fun prepareToRecycleView(
    reactContext: ThemedReactContext,
    view: ReactViewGroup,
  ): ReactViewGroup? {
    if (view is CssViewGroup) {
      view.resetForRecycle()
    }
    return super.prepareToRecycleView(reactContext, view)
  }

  /** The color prop [key] as ARGB, [default] when it is not a color (`colorPropValue`). */
  private fun ReactStylesDiffMap.color(key: String, view: View, default: Int): Int {
    val dynamic = getDynamic(key)
    val value = colorPropValue(dynamic.type.name, dynamic::asDouble, dynamic::asMap)
    return ColorPropConverter.getColor(value, view.context, default)
  }

  /**
   * Replays tracked inline RN visual props onto `ReactViewManager` / `BackgroundStyleApplicator`
   * when CSS paint transitions `YES -> NO`.
   */
  internal fun restoreInlinePropsToReactView(view: CssViewGroup, ip: CssInlinePropsState?) {
    if (ip == null) {
      super.setOpacity(view, 1f)
      super.setBackfaceVisibility(view, "visible")
      view.inlineBackgroundImageRaw?.let { super.setBackgroundImage(view, it) }
      view.inlineBackgroundSizeRaw?.let { super.setBackgroundSize(view, it) }
      view.inlineBackgroundPositionRaw?.let { super.setBackgroundPosition(view, it) }
      view.inlineBackgroundRepeatRaw?.let { super.setBackgroundRepeat(view, it) }
      view.inlineNativeBackgroundRaw?.let { super.setNativeBackground(view, it) }
      view.inlineNativeForegroundRaw?.let { super.setNativeForeground(view, it) }
      view.inlineBoxShadowRaw?.let { super.setBoxShadow(view, it) }
      view.inlineFilterRaw?.let { super.setFilter(view, it) }
      view.inlineTransformRaw?.let { super.setTransform(view, it) }
      view.inlineTransformOriginRaw?.let { super.setTransformOrigin(view, it) }
      super.onAfterUpdateTransaction(view)
      return
    }
    if (ip.backgroundColorSet) {
      super.setBackgroundColor(view, ip.backgroundColorArgb)
    }
    if (ip.opacitySet) {
      super.setOpacity(view, ip.opacity)
    } else {
      super.setOpacity(view, 1f)
    }
    super.setBackfaceVisibility(view, if (ip.backfaceVisible) "visible" else "hidden")

    for (edgeIdx in 0 until BORDER_WIDTH_EDGES.size) {
      val slot = borderWidthIndexToSlot(edgeIdx)
      val w = if (slot >= 0) ip.borderWidths[slot] else null
      if (w != null) {
        BackgroundStyleApplicator.setBorderWidth(view, BORDER_WIDTH_EDGES[edgeIdx], w)
      }
    }
    for (colorIdx in 0 until BORDER_COLOR_EDGES.size) {
      val slot = borderColorIndexToSlot(colorIdx)
      val c = if (slot >= 0) ip.borderColors[slot] else null
      if (c != null) {
        BackgroundStyleApplicator.setBorderColor(view, BORDER_COLOR_EDGES[colorIdx], c)
      }
    }
    val borderStyleStr =
      ip.borderStyleCode?.let { CssInlinePropsState.lineStyleCodeToString(it) } ?: view.inlineBorderStyleRaw
    borderStyleStr?.let { s ->
      BackgroundStyleApplicator.setBorderStyle(view, BorderStyle.fromString(s))
    }
    val radiusProps = BorderRadiusProp.entries
    for (i in 0 until minOf(CssInlinePropsState.RADIUS_COUNT, radiusProps.size)) {
      val len = ip.borderRadii[i] ?: continue
      val lp = LengthPercentage(
        len.value,
        if (len.isPercent) LengthPercentageType.PERCENT else LengthPercentageType.POINT,
      )
      BackgroundStyleApplicator.setBorderRadius(view, radiusProps[i], lp)
    }

    val overflowStr =
      ip.overflowCode?.let { CssInlinePropsState.overflowCodeToString(it) } ?: view.inlineOverflowRaw
    overflowStr?.let { super.setOverflow(view, it) }
    view.inlineBoxShadowRaw?.let { super.setBoxShadow(view, it) }
    ip.outlineWidth?.let { super.setOutlineWidth(view, it) }
    val outlineStyleStr =
      ip.outlineStyleCode?.let { CssInlinePropsState.lineStyleCodeToString(it) } ?: view.inlineOutlineStyleRaw
    outlineStyleStr?.let { super.setOutlineStyle(view, it) }
    ip.outlineColorArgb?.let { super.setOutlineColor(view, it) }
    ip.outlineOffset?.let { super.setOutlineOffset(view, it) }
    view.inlineBackgroundImageRaw?.let { super.setBackgroundImage(view, it) }
    view.inlineBackgroundSizeRaw?.let { super.setBackgroundSize(view, it) }
    view.inlineBackgroundPositionRaw?.let { super.setBackgroundPosition(view, it) }
    view.inlineBackgroundRepeatRaw?.let { super.setBackgroundRepeat(view, it) }
    view.inlineNativeBackgroundRaw?.let { super.setNativeBackground(view, it) }
    view.inlineNativeForegroundRaw?.let { super.setNativeForeground(view, it) }
    val mixBlendStr =
      ip.mixBlendModeCode?.let { CssInlinePropsState.mixBlendModeCodeToString(it) } ?: view.inlineMixBlendModeRaw
    mixBlendStr?.let { super.setMixBlendMode(view, it) }
    view.inlineFilterRaw?.let { super.setFilter(view, it) }
    view.inlineTransformRaw?.let { super.setTransform(view, it) }
    view.inlineTransformOriginRaw?.let { super.setTransformOrigin(view, it) }
    ip.elevation?.let { super.setElevation(view, it) }
    ip.shadowColorArgb?.let { super.setShadowColor(view, it) }

    super.onAfterUpdateTransaction(view)
  }

  private fun parseInlineLength(raw: Dynamic): InlineLength? {
    return when (raw.type) {
      ReadableType.Null -> null
      ReadableType.Number -> {
        val v = raw.asDouble().toFloat()
        if (v.isFinite() && v >= 0f) InlineLength(v, isPercent = false) else null
      }
      ReadableType.String -> {
        val s = raw.asString()?.trim() ?: return null
        if (s.endsWith("%")) {
          val v = s.dropLast(1).toFloatOrNull()
          if (v != null && v.isFinite() && v >= 0f) InlineLength(v, isPercent = true) else null
        } else {
          null
        }
      }
      else -> null
    }
  }

  private fun parseInlineBoxShadows(shadows: ReadableArray?, view: View): List<InlineBoxShadow>? {
    if (shadows == null || shadows.size() == 0) return null
    val out = ArrayList<InlineBoxShadow>(shadows.size())
    for (i in 0 until shadows.size()) {
      val map = shadows.getMap(i) ?: continue
      val parsed = try {
        BoxShadow.parse(map, view.context)
      } catch (_: Throwable) {
        null
      } ?: continue
      out.add(
        InlineBoxShadow(
          offsetX = parsed.offsetX,
          offsetY = parsed.offsetY,
          blurRadius = parsed.blurRadius ?: 0f,
          spreadDistance = parsed.spreadDistance ?: 0f,
          inset = parsed.inset == true,
          argbColor = parsed.color,
        ),
      )
    }
    return out.ifEmpty { null }
  }

  private fun parseInlineFilters(filters: ReadableArray?): List<InlineFilter>? {
    if (filters == null || filters.size() == 0) return null
    val out = ArrayList<InlineFilter>(filters.size())
    for (i in 0 until filters.size()) {
      val map = filters.getMap(i) ?: continue
      val it = map.entryIterator
      if (!it.hasNext()) continue
      val entry = it.next()
      val name = entry.key
      if (name == "dropShadow") {
        val dsMap = entry.value as? ReadableMap ?: continue
        val ox = if (dsMap.hasKey("offsetX")) dsMap.getDouble("offsetX").toFloat() else 0f
        val oy = if (dsMap.hasKey("offsetY")) dsMap.getDouble("offsetY").toFloat() else 0f
        val sd = if (dsMap.hasKey("standardDeviation")) dsMap.getDouble("standardDeviation").toFloat() else 0f
        val col = if (dsMap.hasKey("color") && !dsMap.isNull("color")) dsMap.getInt("color") else null
        out.add(InlineFilter.DropShadow(ox, oy, sd, col))
      } else {
        val op = CssInlinePropsState.parseFilterOp(name) ?: continue
        val amount = (entry.value as? Number)?.toFloat() ?: continue
        out.add(InlineFilter.Amount(op, amount))
      }
    }
    return out.ifEmpty { null }
  }

  companion object {
    const val REACT_CLASS: String = "NucCssView"

    init {
      NucRnNativeRuntime.ensureLoaded()
    }

    // Matches `ReactViewManager.setBorderWidth` @ReactPropGroup order:
    // [BORDER_WIDTH, LEFT, RIGHT, TOP, BOTTOM, START, END]
    private val BORDER_WIDTH_EDGES = arrayOf(
      LogicalEdge.ALL,
      LogicalEdge.LEFT,
      LogicalEdge.RIGHT,
      LogicalEdge.TOP,
      LogicalEdge.BOTTOM,
      LogicalEdge.START,
      LogicalEdge.END,
    )

    // Matches `ReactViewManager.setBorderColor` @ReactPropGroup order:
    // [ALL, LEFT, RIGHT, TOP, BOTTOM, START, END, BLOCK, BLOCK_END, BLOCK_START]
    private val BORDER_COLOR_EDGES = arrayOf(
      LogicalEdge.ALL,
      LogicalEdge.LEFT,
      LogicalEdge.RIGHT,
      LogicalEdge.TOP,
      LogicalEdge.BOTTOM,
      LogicalEdge.START,
      LogicalEdge.END,
      LogicalEdge.BLOCK,
      LogicalEdge.BLOCK_END,
      LogicalEdge.BLOCK_START,
    )

    private fun borderWidthIndexToSlot(index: Int): Int =
      when (index) {
        0 -> CssInlinePropsState.EDGE_ALL
        1 -> CssInlinePropsState.EDGE_LEFT
        2 -> CssInlinePropsState.EDGE_RIGHT
        3 -> CssInlinePropsState.EDGE_TOP
        4 -> CssInlinePropsState.EDGE_BOTTOM
        5 -> CssInlinePropsState.EDGE_START
        6 -> CssInlinePropsState.EDGE_END
        else -> -1
      }

    private fun borderColorIndexToSlot(index: Int): Int =
      when (index) {
        0 -> CssInlinePropsState.EDGE_ALL
        1 -> CssInlinePropsState.EDGE_LEFT
        2 -> CssInlinePropsState.EDGE_RIGHT
        3 -> CssInlinePropsState.EDGE_TOP
        4 -> CssInlinePropsState.EDGE_BOTTOM
        5 -> CssInlinePropsState.EDGE_START
        6 -> CssInlinePropsState.EDGE_END
        7 -> CssInlinePropsState.EDGE_BLOCK
        8 -> CssInlinePropsState.EDGE_BLOCK_END
        9 -> CssInlinePropsState.EDGE_BLOCK_START
        else -> -1
      }
  }
}
