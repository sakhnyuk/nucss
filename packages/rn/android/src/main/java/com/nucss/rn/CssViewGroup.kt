package com.nucss.rn

import android.content.Context
import android.content.res.Configuration
import android.graphics.Canvas
import android.graphics.Path
import android.graphics.drawable.Drawable
import android.os.Build
import android.view.MotionEvent
import android.view.View
import com.facebook.proguard.annotations.DoNotStrip
import com.facebook.react.R
import com.facebook.react.bridge.ReadableArray
import com.facebook.react.bridge.ReadableMap
import com.facebook.react.uimanager.BackgroundStyleApplicator
import com.facebook.react.uimanager.PointerEvents
import com.facebook.react.uimanager.TransformHelper
import com.facebook.react.views.view.ReactDrawableHelper
import com.facebook.react.views.view.ReactViewGroup
import com.nucss.paint.CssContainerView
import com.nucss.paint.CssHitTarget
import com.nucss.paint.CssPaint
import com.nucss.paint.DropShadowDrawer
import com.nucss.paint.MaskDrawable
import com.nucss.paint.OutlineDrawable
import com.nucss.paint.ViewPaint
import java.nio.ByteBuffer

/**
 * Android Fabric host view for `@nucss/rn` `<CssView>` (`NucCssView`).
 *
 * Implements single-painter ownership (`CssPaint` owns drawables, borders, radii, shadows,
 * outlines, masks, transforms, filters, and clipping whenever [hasCssPaint] is `true`),
 * zero-copy `CssViewState` delivery (`motion` strictly before `paint`), inner-padding clipping
 * (`childClip` + `cssClipsContent`), `DropShadowDrawer` pre-draw rendering, and conflict-free
 * `-nuc-hit` / RN `pointerEvents` hit-testing.
 */
@DoNotStrip
class CssViewGroup(context: Context) : ReactViewGroup(context), CssContainerView {
  /** Direct reference to this view's [ViewPaint], avoiding `WeakHashMap` lookups on the hot path. */
  override var viewPaint: ViewPaint? = null

  /** `filter: drop-shadow()` drawer when rendered without per-frame `RenderEffect` blur. */
  override var dropShadowDrawer: DropShadowDrawer? = null

  /** Inner padding-box child clip path supplied by `BoxStyle`; `null` when unclipped or rect-only. */
  override var childClip: Path? = null
    set(value) {
      if (field === value) return
      field = value
      invalidate()
    }

  /** Engine `-nuc-hit` bitmask (`NOT_SELF = 1`, `NOT_SUBTREE = 2`). */
  override var cssHitMode: Int = 0
    set(value) {
      if (field == value) return
      field = value
      syncPointerEventsToSuper()
    }

  /** Whether `CssPaint` is currently the authoritative single painter for this view. */
  var hasCssPaint: Boolean = false
    internal set

  /** Monotonic revisions already delivered from `CssViewState` on the UI thread. */
  var lastPaintRev: Long = 0L
    internal set
  var lastMotionRev: Long = 0L
    internal set

  /**
   * One-shot flag set when `createView` already received post-commit styled props
   * (`isCreate && CssViewState.initialized`), allowing `NucPreallocPatcher` to skip a redundant
   * synchronous `updateProperties` pass without risking missed preallocated views.
   */
  internal var createdWithCommittedProps: Boolean = false

  internal fun consumeCreatedWithCommittedProps(): Boolean {
    if (!createdWithCommittedProps) return false
    createdWithCommittedProps = false
    return true
  }

  /** Lazily allocated inline visual property tracker (zero allocation for pure-className native-paint views). */
  internal var inlinePropsOrNull: CssInlinePropsState? = null
  internal val inlineProps: CssInlinePropsState
    get() = inlinePropsOrNull ?: CssInlinePropsState().also { inlinePropsOrNull = it }
  internal var hasBoundsDependentInline: Boolean = false
  internal var inlineVisualsDirty: Boolean = false
  internal var needsHostReconcile: Boolean = false

  // Raw RN prop snapshots kept for clean `YES -> NO` restoration back to `ReactViewManager`.
  internal var inlineTransformRaw: ReadableArray? = null
  internal var inlineTransformOriginRaw: ReadableArray? = null
  internal var inlineBoxShadowRaw: ReadableArray? = null
  internal var inlineFilterRaw: ReadableArray? = null
  internal var inlineBackgroundImageRaw: ReadableArray? = null
  internal var inlineBackgroundSizeRaw: ReadableArray? = null
  internal var inlineBackgroundPositionRaw: ReadableArray? = null
  internal var inlineBackgroundRepeatRaw: ReadableArray? = null
  internal var inlineMixBlendModeRaw: String? = null
  internal var inlineOverflowRaw: String? = null
  internal var inlineBorderStyleRaw: String? = null
  internal var inlineOutlineStyleRaw: String? = null
  internal var inlineNativeBackgroundRaw: ReadableMap? = null
  internal var inlineNativeForegroundRaw: ReadableMap? = null
  internal var nativeFeedbackStateOrNull: NativeFeedbackState? = null
  internal val nativeFeedbackState: NativeFeedbackState
    get() = nativeFeedbackStateOrNull ?: NativeFeedbackState().also { nativeFeedbackStateOrNull = it }
  private var cssPaintFeedbackDrawable: Drawable? = null

  internal var ownerManager: CssViewManager? = null

  private var rnPointerEvents: PointerEvents = PointerEvents.AUTO
  private var cssClipsContent: Boolean = false
  private var rnImportantForAccessibility: Int = View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
  private var cssHiddenForAccessibility: Boolean = false

  internal val inlineClipsContent: Boolean
    get() = inlinePropsOrNull?.clipsContent == true

  // --- Pointer events & `-nuc-hit` coordination ---

  override var pointerEvents: PointerEvents
    get() = effectivePointerEvents()
    set(value) {
      rnPointerEvents = value
      super.pointerEvents = effectivePointerEvents()
    }

  private fun effectivePointerEvents(): PointerEvents {
    val rnMode = when (rnPointerEvents) {
      PointerEvents.AUTO -> InlineHitMode.AUTO
      PointerEvents.NONE -> InlineHitMode.NONE
      PointerEvents.BOX_NONE -> InlineHitMode.BOX_NONE
      PointerEvents.BOX_ONLY -> InlineHitMode.BOX_ONLY
    }
    return when (resolveEffectiveHitMode(rnMode, cssHitMode)) {
      InlineHitMode.AUTO -> PointerEvents.AUTO
      InlineHitMode.NONE -> PointerEvents.NONE
      InlineHitMode.BOX_NONE -> PointerEvents.BOX_NONE
      InlineHitMode.BOX_ONLY -> PointerEvents.BOX_ONLY
    }
  }

  private fun syncPointerEventsToSuper() {
    super.pointerEvents = effectivePointerEvents()
  }

  override fun dispatchTouchEvent(ev: MotionEvent): Boolean {
    if ((cssHitMode and CssHitTarget.NOT_SUBTREE) != 0) return false
    return super.dispatchTouchEvent(ev)
  }

  override fun onInterceptTouchEvent(event: MotionEvent): Boolean {
    if ((cssHitMode and (CssHitTarget.NOT_SELF or CssHitTarget.NOT_SUBTREE)) != 0) return false
    return super.onInterceptTouchEvent(event)
  }

  override fun onTouchEvent(event: MotionEvent): Boolean {
    if ((cssHitMode and (CssHitTarget.NOT_SELF or CssHitTarget.NOT_SUBTREE)) != 0) return false
    return super.onTouchEvent(event)
  }

  // --- Overflow & clipping ---

  override var overflow: String?
    get() = if (hasCssPaint) {
      if (cssClipsContent) "hidden" else "visible"
    } else {
      super.overflow
    }
    set(value) {
      super.overflow = value
    }

  internal fun setCssClipsContent(clips: Boolean) {
    if (cssClipsContent == clips) return
    cssClipsContent = clips
    invalidate()
  }

  // --- Accessibility coordination for `visibility: hidden` ---

  internal fun setRnImportantForAccessibility(importance: Int) {
    rnImportantForAccessibility = importance
    if (!cssHiddenForAccessibility) {
      importantForAccessibility = importance
    }
  }

  internal fun setCssHiddenForAccessibility(hidden: Boolean) {
    if (cssHiddenForAccessibility == hidden) return
    cssHiddenForAccessibility = hidden
    importantForAccessibility =
      if (hidden) View.IMPORTANT_FOR_ACCESSIBILITY_NO else rnImportantForAccessibility
  }

  // --- Drawing, shadow invalidation, resize, theme ---

  override fun draw(canvas: Canvas) {
    dropShadowDrawer?.drawBefore(canvas) { super.draw(it) }
    super.draw(canvas)
  }

  override fun dispatchDraw(canvas: Canvas) {
    if (hasCssPaint) {
      val clip = childClip
      if (clip != null) {
        val save = canvas.save()
        canvas.clipPath(clip)
        super.dispatchDraw(canvas)
        canvas.restoreToCount(save)
        return
      }
      if (cssClipsContent && width > 0 && height > 0) {
        val save = canvas.save()
        canvas.clipRect(0, 0, width, height)
        super.dispatchDraw(canvas)
        canvas.restoreToCount(save)
        return
      }
    }
    super.dispatchDraw(canvas)
  }

  override fun onDescendantInvalidated(child: View, target: View) {
    dropShadowDrawer?.onDescendantInvalidated(target)
    super.onDescendantInvalidated(child, target)
  }

  override fun onViewAdded(child: View) {
    super.onViewAdded(child)
    dropShadowDrawer?.markDirty()
  }

  override fun onViewRemoved(child: View) {
    super.onViewRemoved(child)
    dropShadowDrawer?.markDirty()
  }

  override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
    super.onSizeChanged(w, h, oldw, oldh)
    dropShadowDrawer?.markDirty()
    if (hasCssPaint && (w != oldw || h != oldh)) {
      if (hasBoundsDependentInline) {
        syncInlineVisualsToCssPaint()
      }
      CssPaint.resized(this)
    }
  }

  override fun onConfigurationChanged(newConfig: Configuration) {
    super.onConfigurationChanged(newConfig)
    if (hasCssPaint) {
      if (nativeFeedbackStateOrNull?.activeSlot(hasCssPaint = true) != null &&
        nativeFeedbackStateOrNull?.activeSlot(hasCssPaint = true) != NativeFeedbackSlot.NONE
      ) {
        syncNativeFeedbackInCssPaintMode()
      }
      if (CssPaint.existing(this)?.needsTraits == true) {
        NucColorRoles.onViewConfigurationChanged(newConfig)
      }
    }
  }

  // --- Zero-copy `CssViewState` JNI callbacks (strictly `motion` before `paint`) ---

  @DoNotStrip
  @Suppress("unused")
  fun onNativeMotionState(rev: Long, buffer: ByteBuffer?) {
    lastMotionRev = rev
    if (buffer != null && buffer.hasRemaining()) {
      CssPaint.motion(buffer, this)
    }
  }

  @DoNotStrip
  @Suppress("unused")
  fun onNativePaintState(rev: Long, buffer: ByteBuffer?, baselineInline: ByteBuffer?) {
    lastPaintRev = rev
    if (buffer != null && buffer.hasRemaining()) {
      val enteringCssPaint = !hasCssPaint
      if (enteringCssPaint) {
        // Transition `NO -> YES`: strip RN drawables/effects cleanly before `CssPaint` captures
        // baselines, hydrate author inline visuals from C++ `baselineProps` (excluding any prior
        // `NativePaint` CSS values), and populate `InlineCascade` before applying the CSS batch.
        prepareForCssPaintHandoff()
        hasCssPaint = true
        val hasRawTransform = inlineTransformRaw != null && inlineTransformRaw!!.size() > 0
        if (baselineInline != null && baselineInline.hasRemaining()) {
          val ip = inlineProps
          ip.hydrateFromBaselineBuffer(baselineInline)
          if (hasRawTransform) {
            ip.hasTransform = true
          }
        } else if (hasRawTransform) {
          val ip = inlineProps
          ip.reset()
          ip.hasTransform = true
        } else {
          inlinePropsOrNull?.reset()
          inlinePropsOrNull = null
        }
        syncInlineVisualsToCssPaint()
      }
      CssPaint.apply(buffer, this)
      if (enteringCssPaint &&
        nativeFeedbackStateOrNull != null &&
        nativeFeedbackStateOrNull!!.activeSlot(hasCssPaint = true) != NativeFeedbackSlot.NONE
      ) {
        syncNativeFeedbackInCssPaintMode()
      }
    } else if (hasCssPaint) {
      // Transition `YES -> NO`: fully reset `CssPaint` (including `InlineCascade` and `ViewMotion`),
      // remove any `CssPaint`-mode feedback ripple, hand ownership back to `ReactViewManager`,
      // replay active inline RN visual props, and release `inlinePropsOrNull` so no `NativePaint`
      // CSS values linger if the view later re-enters `CssPaint`.
      CssPaint.reset(this)
      clearCssPaintFeedbackDrawable()
      hasCssPaint = false
      hasBoundsDependentInline = false
      cssHitMode = 0
      cssClipsContent = false
      childClip = null
      setCssHiddenForAccessibility(false)
      val toRestore = inlinePropsOrNull
      inlinePropsOrNull = null
      ownerManager?.restoreInlinePropsToReactView(this, toRestore)
    }
  }

  /**
   * Resets RN visual drawables, transforms, filters, and clipping before `CssPaint` takes over
   * (must run strictly BEFORE `hasCssPaint = true`).
   */
  private fun prepareForCssPaintHandoff() {
    ownerManager?.detachBaseLayoutListener(this)
    // Clear `ReactViewGroup.nativeBackgroundMap` / `nativeForegroundMap` before resetting
    // `BackgroundStyleApplicator` so `super.onConfigurationChanged` never re-applies
    // `BackgroundStyleApplicator.setFeedbackUnderlay` on top of `BoxDrawable`.
    ownerManager?.clearSuperNativeBackground(this)
    ownerManager?.clearSuperNativeForeground(this)
    BackgroundStyleApplicator.reset(this)
    super.overflow = "visible"
    setTag(R.id.filter, null)
    setTag(R.id.mix_blend_mode, null)
    setTag(R.id.transform, null)
    setTag(R.id.transform_origin, null)
    setTag(R.id.invalidate_transform, null)
    if (skewAnimationMatrixTagId != 0) {
      setTag(skewAnimationMatrixTagId, null)
    }
    alpha = 1f
    translationX = 0f
    translationY = 0f
    rotation = 0f
    rotationX = 0f
    rotationY = 0f
    scaleX = 1f
    scaleY = 1f
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
      resetPivot()
    }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
      animationMatrix = null
    }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
      setRenderEffect(null)
    }
    setLayerType(View.LAYER_TYPE_NONE, null)
    elevation = 0f
  }

  /** Encodes active RN inline visual props into `CssPaint`'s `InlineCascade`. */
  internal fun syncInlineVisualsToCssPaint() {
    if (!hasCssPaint) return
    val ip = inlinePropsOrNull
    if (ip == null || !ip.hasAnyInlineVisual) {
      hasBoundsDependentInline = false
      CssPaint.setInlineSnapshot(this, emptyMap())
      return
    }
    val density = resources.displayMetrics.density.let { if (it > 0f) it else 1f }
    val widthDp = width / density
    val heightDp = height / density
    val isRtl = layoutDirection == View.LAYOUT_DIRECTION_RTL

    val resolvedMatrix: List<Float>? =
      if (ip.hasTransform) {
        val rawT = inlineTransformRaw
        if (rawT != null && rawT.size() > 0) {
          try {
            TransformHelper.processTransform(
              rawT,
              sharedTransformScratch,
              widthDp,
              heightDp,
              inlineTransformOriginRaw,
            )
            List(16) { i -> sharedTransformScratch[i].toFloat() }
          } catch (_: Throwable) {
            null
          }
        } else {
          null
        }
      } else {
        null
      }

    val snapshot = ip.buildSnapshot(widthDp, heightDp, isRtl, resolvedMatrix)
    hasBoundsDependentInline = snapshot.hasBoundsDependentInline
    CssPaint.setInlineSnapshot(this, snapshot.records)
  }

  /**
   * Applies `nativeBackgroundAndroid` (e.g. `<TouchableNativeFeedback>`) or `nativeForegroundAndroid`
   * safely in the inner `foreground` slot (under `MaskDrawable` / `OutlineDrawable`) while
   * `CssPaint` owns `view.background`, avoiding `BoxDrawable <-> CompositeBackgroundDrawable` cycles.
   */
  internal fun syncNativeFeedbackInCssPaintMode() {
    if (!hasCssPaint) return
    val map = when (nativeFeedbackState.activeSlot(hasCssPaint = true)) {
      NativeFeedbackSlot.CSS_PAINT_FOREGROUND_NATIVE -> inlineNativeForegroundRaw
      NativeFeedbackSlot.CSS_PAINT_FOREGROUND_RIPPLE -> inlineNativeBackgroundRaw
      else -> null
    }
    if (map == null) {
      clearCssPaintFeedbackDrawable()
      return
    }
    val drawable = try {
      ReactDrawableHelper.createDrawableFromJSDescription(context, map)
    } catch (_: Throwable) {
      null
    }
    val old = cssPaintFeedbackDrawable
    cssPaintFeedbackDrawable = drawable
    setInnerForegroundDrawable(drawable)
    if (old != null && old !== drawable) {
      old.callback = null
    }
  }

  private fun clearCssPaintFeedbackDrawable() {
    val old = cssPaintFeedbackDrawable ?: return
    cssPaintFeedbackDrawable = null
    val current = foreground
    if (current is MaskDrawable) {
      val inner = current.drawable
      if (inner is OutlineDrawable) {
        if (inner.drawable === old) {
          inner.drawable = null
          inner.adopt()
          current.adopt()
          current.invalidateSelf()
        }
      } else if (inner === old) {
        current.drawable = null
        current.adopt()
        current.invalidateSelf()
      }
    } else if (current is OutlineDrawable) {
      if (current.drawable === old) {
        current.drawable = null
        current.adopt()
        current.invalidateSelf()
      }
    } else if (current === old) {
      foreground = null
    }
    old.callback = null
  }

  private fun setInnerForegroundDrawable(next: Drawable?) {
    val current = foreground
    if (current is MaskDrawable) {
      val inner = current.drawable
      if (inner is OutlineDrawable) {
        inner.drawable = next
        inner.adopt()
        current.adopt()
      } else {
        current.drawable = next
        current.adopt()
      }
      current.invalidateSelf()
    } else if (current is OutlineDrawable) {
      current.drawable = next
      current.adopt()
      current.invalidateSelf()
    } else {
      foreground = next
    }
  }

  /** Full cleanup for `onDropViewInstance` and `prepareToRecycleView` (FlashList / RN recycling). */
  internal fun resetForRecycle() {
    if (hasCssPaint || lastPaintRev > 0L || lastMotionRev > 0L || viewPaint != null) {
      CssPaint.reset(this)
    }
    clearCssPaintFeedbackDrawable()
    ownerManager?.clearSuperNativeBackground(this)
    ownerManager?.clearSuperNativeForeground(this)
    hasCssPaint = false
    lastPaintRev = 0L
    lastMotionRev = 0L
    createdWithCommittedProps = false
    hasBoundsDependentInline = false
    inlineVisualsDirty = false
    needsHostReconcile = false
    cssHitMode = 0
    cssClipsContent = false
    childClip = null
    dropShadowDrawer?.configure(0f, 0f, 0f, 0, false)
    dropShadowDrawer = null
    rnPointerEvents = PointerEvents.AUTO
    super.pointerEvents = PointerEvents.AUTO
    cssHiddenForAccessibility = false
    rnImportantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
    importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
    inlinePropsOrNull = null
    nativeFeedbackStateOrNull?.reset()
    inlineTransformRaw = null
    inlineTransformOriginRaw = null
    inlineBoxShadowRaw = null
    inlineFilterRaw = null
    inlineBackgroundImageRaw = null
    inlineBackgroundSizeRaw = null
    inlineBackgroundPositionRaw = null
    inlineBackgroundRepeatRaw = null
    inlineMixBlendModeRaw = null
    inlineOverflowRaw = null
    inlineBorderStyleRaw = null
    inlineOutlineStyleRaw = null
    inlineNativeBackgroundRaw = null
    inlineNativeForegroundRaw = null
  }

  private companion object {
    /** Main-thread-only scratch buffer for `TransformHelper.processTransform` (avoids per-view DoubleArray(16)). */
    val sharedTransformScratch = DoubleArray(16)

    /** `R.id.skew_animation_matrix` was introduced in React Native 0.87+; resolve lazily for 0.82–0.86 compatibility. */
    val skewAnimationMatrixTagId: Int =
        runCatching { R.id::class.java.getField("skew_animation_matrix").getInt(null) }
            .getOrDefault(0)
  }
}
