package com.nucss.rn

import com.nucss.paint.CssBlendMode
import com.nucss.paint.CssFilterOp
import com.nucss.paint.CssHitTarget
import com.nucss.paint.CssLineStyle
import com.nucss.paint.CssOverflow
import com.nucss.paint.CssTransform3Op
import com.nucss.paint.Filter
import com.nucss.paint.SID
import com.nucss.paint.Shadow
import com.nucss.paint.StyleValue
import com.nucss.paint.Transform3Function
import java.lang.reflect.Method
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.max
import kotlin.math.min

/** Platform-independent mirror of React Native's `PointerEvents` for JVM-testable hit-mode resolution. */
enum class InlineHitMode {
  AUTO,
  NONE,
  BOX_NONE,
  BOX_ONLY,
}

/**
 * Combines React Native's `pointerEvents` prop with CSS `-nuc-hit` bitmask (`CssHitTarget.NOT_SELF` = 1,
 * `CssHitTarget.NOT_SUBTREE` = 2) so both Android touch dispatch and RN `TouchTargetHelper` honor CSS
 * `pointer-events` / `visibility: hidden` / `display: contents` without losing the author's RN prop.
 */
fun resolveEffectiveHitMode(rnMode: InlineHitMode, cssHitMode: Int): InlineHitMode {
  if ((cssHitMode and CssHitTarget.NOT_SUBTREE) != 0) {
    return InlineHitMode.NONE
  }
  if ((cssHitMode and CssHitTarget.NOT_SELF) != 0) {
    return when (rnMode) {
      InlineHitMode.NONE, InlineHitMode.BOX_ONLY -> InlineHitMode.NONE
      InlineHitMode.AUTO, InlineHitMode.BOX_NONE -> InlineHitMode.BOX_NONE
    }
  }
  return rnMode
}

/**
 * Active native ripple/feedback slot for `nativeBackgroundAndroid` and `nativeForegroundAndroid`
 * across `CssPaint` ownership transitions (`NO -> YES -> update -> YES -> NO -> recycle`).
 *
 * While `hasCssPaint == true`, `nativeBackgroundAndroid` MUST NOT delegate to
 * `ReactViewManager.setNativeBackground` / `BackgroundStyleApplicator.setFeedbackUnderlay`, because
 * RN wraps `view.background` (`BoxDrawable`) inside `CompositeBackgroundDrawable`, and `CssPaint`'s
 * `BoxStyle.rewrap` then re-wraps `CompositeBackgroundDrawable` inside `BoxDrawable`, creating a
 * `DrawableWrapper` cycle that throws `StackOverflowError` on draw/invalidate. Instead, the ripple
 * is placed in the inner `view.foreground` slot unless `nativeForegroundAndroid` occupies it.
 */
enum class NativeFeedbackSlot {
  NONE,
  RN_NATIVE_BACKGROUND,
  RN_NATIVE_FOREGROUND,
  CSS_PAINT_FOREGROUND_RIPPLE,
  CSS_PAINT_FOREGROUND_NATIVE,
}

/** Pure-Kotlin state tracker for `nativeBackgroundAndroid` / `nativeForegroundAndroid` ownership. */
class NativeFeedbackState {
  var hasNativeBackground: Boolean = false
  var hasNativeForeground: Boolean = false

  fun activeSlot(hasCssPaint: Boolean): NativeFeedbackSlot =
    if (hasCssPaint) {
      when {
        hasNativeForeground -> NativeFeedbackSlot.CSS_PAINT_FOREGROUND_NATIVE
        hasNativeBackground -> NativeFeedbackSlot.CSS_PAINT_FOREGROUND_RIPPLE
        else -> NativeFeedbackSlot.NONE
      }
    } else {
      when {
        hasNativeForeground -> NativeFeedbackSlot.RN_NATIVE_FOREGROUND
        hasNativeBackground -> NativeFeedbackSlot.RN_NATIVE_BACKGROUND
        else -> NativeFeedbackSlot.NONE
      }
    }

  fun shouldDelegateNativeBackgroundToSuper(hasCssPaint: Boolean): Boolean = !hasCssPaint

  fun shouldDelegateNativeForegroundToSuper(hasCssPaint: Boolean): Boolean = !hasCssPaint

  fun reset() {
    hasNativeBackground = false
    hasNativeForeground = false
  }
}

data class InlineLength(val value: Float, val isPercent: Boolean)

data class InlineBoxShadow(
  val offsetX: Float,
  val offsetY: Float,
  val blurRadius: Float,
  val spreadDistance: Float,
  val inset: Boolean,
  val argbColor: Int?,
)

sealed class InlineFilter {
  data class Amount(val op: CssFilterOp, val value: Float) : InlineFilter()
  data class DropShadow(
    val offsetX: Float,
    val offsetY: Float,
    val standardDeviation: Float,
    val argbColor: Int?,
  ) : InlineFilter()
}

/**
 * Pure-Kotlin tracker for active React Native inline visual properties on a `CssViewGroup`.
 *
 * Converts active RN inline visual props into `com.nucss.paint` `(SID, StyleValue)` snapshots for
 * `CssPaint.setInlineSnapshot` (matching iOS `CssViewComponentView.mm::encodeInlineVisualsFromViewProps`
 * and C++ `NucRnCommitHook.cpp::extractInlineLayoutFromViewProps`), while preserving raw values for
 * clean `YES -> NO` handoff back to `ReactViewManager`.
 */
class CssInlinePropsState {
  companion object {
    // Border width / color edge slots.
    const val EDGE_ALL = 0
    const val EDGE_LEFT = 1
    const val EDGE_RIGHT = 2
    const val EDGE_TOP = 3
    const val EDGE_BOTTOM = 4
    const val EDGE_START = 5
    const val EDGE_END = 6
    const val EDGE_HORIZONTAL = 7
    const val EDGE_VERTICAL = 8
    const val EDGE_BLOCK = 9
    const val EDGE_BLOCK_START = 10
    const val EDGE_BLOCK_END = 11
    const val EDGE_COUNT = 12

    // Border radius corner slots matching `ReactViewManager.setBorderRadius` @ReactPropGroup order.
    const val RADIUS_ALL = 0
    const val RADIUS_TOP_LEFT = 1
    const val RADIUS_TOP_RIGHT = 2
    const val RADIUS_BOTTOM_RIGHT = 3
    const val RADIUS_BOTTOM_LEFT = 4
    const val RADIUS_TOP_START = 5
    const val RADIUS_TOP_END = 6
    const val RADIUS_BOTTOM_START = 7
    const val RADIUS_BOTTOM_END = 8
    const val RADIUS_END_END = 9
    const val RADIUS_END_START = 10
    const val RADIUS_START_END = 11
    const val RADIUS_START_START = 12
    const val RADIUS_COUNT = 13

    fun argbToRgba(argb: Int): StyleValue.Rgba =
      StyleValue.Rgba(
        (argb ushr 16) and 0xFF,
        (argb ushr 8) and 0xFF,
        argb and 0xFF,
        (argb ushr 24) and 0xFF,
      )

    fun parseBorderStyleCode(style: String?): Int? =
      when (style?.lowercase()) {
        null -> null
        "solid" -> CssLineStyle.SOLID.code
        "dashed" -> CssLineStyle.DASHED.code
        "dotted" -> CssLineStyle.DOTTED.code
        else -> CssLineStyle.SOLID.code
      }

    fun parseOutlineStyleCode(style: String?): Int? =
      when (style?.lowercase()) {
        null -> null
        "solid" -> CssLineStyle.SOLID.code
        "dashed" -> CssLineStyle.DASHED.code
        "dotted" -> CssLineStyle.DOTTED.code
        else -> CssLineStyle.SOLID.code
      }

    fun parseOverflowCode(overflow: String?): Int? =
      when (overflow?.lowercase()) {
        null -> null
        "visible" -> CssOverflow.VISIBLE.code
        "hidden" -> CssOverflow.HIDDEN.code
        "scroll" -> CssOverflow.SCROLL.code
        "clip" -> CssOverflow.CLIP.code
        else -> CssOverflow.VISIBLE.code
      }

    fun parseMixBlendModeCode(mode: String?): Int? =
      when (mode?.lowercase()) {
        null -> null
        "normal" -> CssBlendMode.NORMAL.code
        "multiply" -> CssBlendMode.MULTIPLY.code
        "screen" -> CssBlendMode.SCREEN.code
        "overlay" -> CssBlendMode.OVERLAY.code
        "darken" -> CssBlendMode.DARKEN.code
        "lighten" -> CssBlendMode.LIGHTEN.code
        "color-dodge" -> CssBlendMode.COLOR_DODGE.code
        "color-burn" -> CssBlendMode.COLOR_BURN.code
        "hard-light" -> CssBlendMode.HARD_LIGHT.code
        "soft-light" -> CssBlendMode.SOFT_LIGHT.code
        "difference" -> CssBlendMode.DIFFERENCE.code
        "exclusion" -> CssBlendMode.EXCLUSION.code
        "hue" -> CssBlendMode.HUE.code
        "saturation" -> CssBlendMode.SATURATION.code
        "color" -> CssBlendMode.COLOR.code
        "luminosity" -> CssBlendMode.LUMINOSITY.code
        "plus-lighter" -> CssBlendMode.PLUS_LIGHTER.code
        else -> null
      }

    fun parseFilterOp(name: String): CssFilterOp? =
      when (name) {
        "blur" -> CssFilterOp.BLUR
        "brightness" -> CssFilterOp.BRIGHTNESS
        "contrast" -> CssFilterOp.CONTRAST
        "grayscale" -> CssFilterOp.GRAYSCALE
        "hueRotate" -> CssFilterOp.HUE_ROTATE
        "invert" -> CssFilterOp.INVERT
        "opacity" -> CssFilterOp.OPACITY
        "saturate" -> CssFilterOp.SATURATE
        "sepia" -> CssFilterOp.SEPIA
        else -> null
      }

    fun lineStyleCodeToString(code: Int): String =
      when (code) {
        CssLineStyle.DASHED.code -> "dashed"
        CssLineStyle.DOTTED.code -> "dotted"
        else -> "solid"
      }

    fun overflowCodeToString(code: Int): String =
      when (code) {
        CssOverflow.HIDDEN.code -> "hidden"
        CssOverflow.SCROLL.code -> "scroll"
        CssOverflow.CLIP.code -> "clip"
        else -> "visible"
      }

    fun mixBlendModeCodeToString(code: Int): String? =
      when (code) {
        CssBlendMode.NORMAL.code -> "normal"
        CssBlendMode.MULTIPLY.code -> "multiply"
        CssBlendMode.SCREEN.code -> "screen"
        CssBlendMode.OVERLAY.code -> "overlay"
        CssBlendMode.DARKEN.code -> "darken"
        CssBlendMode.LIGHTEN.code -> "lighten"
        CssBlendMode.COLOR_DODGE.code -> "color-dodge"
        CssBlendMode.COLOR_BURN.code -> "color-burn"
        CssBlendMode.HARD_LIGHT.code -> "hard-light"
        CssBlendMode.SOFT_LIGHT.code -> "soft-light"
        CssBlendMode.DIFFERENCE.code -> "difference"
        CssBlendMode.EXCLUSION.code -> "exclusion"
        CssBlendMode.HUE.code -> "hue"
        CssBlendMode.SATURATION.code -> "saturation"
        CssBlendMode.COLOR.code -> "color"
        CssBlendMode.LUMINOSITY.code -> "luminosity"
        CssBlendMode.PLUS_LIGHTER.code -> "plus-lighter"
        else -> null
      }

    val EMPTY_SNAPSHOT = Snapshot(emptyMap(), false)

    val IDENTITY_MATRIX_3D: List<Float> = listOf(
      1f, 0f, 0f, 0f,
      0f, 1f, 0f, 0f,
      0f, 0f, 1f, 0f,
      0f, 0f, 0f, 1f,
    )
  }

  data class Snapshot(
    val records: Map<Int, StyleValue>,
    val hasBoundsDependentInline: Boolean,
  )

  var backgroundColorSet: Boolean = false
  var backgroundColorArgb: Int = 0

  var opacitySet: Boolean = false
  var opacity: Float = 1f

  val borderWidths: Array<Float?> = arrayOfNulls(EDGE_COUNT)
  val borderColors: Array<Int?> = arrayOfNulls(EDGE_COUNT)
  var borderStyleCode: Int? = null
  val borderRadii: Array<InlineLength?> = arrayOfNulls(RADIUS_COUNT)

  var overflowCode: Int? = null
  var boxShadows: List<InlineBoxShadow>? = null

  var outlineWidth: Float? = null
  var outlineStyleCode: Int? = null
  var outlineColorArgb: Int? = null
  var outlineOffset: Float? = null

  var filters: List<InlineFilter>? = null
  var mixBlendModeCode: Int? = null
  var hasTransform: Boolean = false

  var backfaceVisible: Boolean = true
  var elevation: Float? = null
  var shadowColorArgb: Int? = null

  val clipsContent: Boolean
    get() =
      overflowCode == CssOverflow.HIDDEN.code ||
        overflowCode == CssOverflow.SCROLL.code ||
        overflowCode == CssOverflow.CLIP.code

  /**
   * O(1) allocation-free check for whether any inline visual property is currently set.
   * Lets `CssViewGroup.syncInlineVisualsToCssPaint()` skip `HashMap` and array allocations
   * on views with no inline visual styles (the common case).
   */
  val hasAnyInlineVisual: Boolean
    get() {
      if (backgroundColorSet ||
        opacitySet ||
        borderStyleCode != null ||
        overflowCode != null ||
        !boxShadows.isNullOrEmpty() ||
        outlineWidth != null ||
        outlineStyleCode != null ||
        outlineColorArgb != null ||
        outlineOffset != null ||
        hasTransform ||
        !filters.isNullOrEmpty() ||
        mixBlendModeCode != null
      ) {
        return true
      }
      for (i in 0 until EDGE_COUNT) {
        if (borderWidths[i] != null || borderColors[i] != null) return true
      }
      for (i in 0 until RADIUS_COUNT) {
        if (borderRadii[i] != null) return true
      }
      return false
    }

  fun reset() {
    backgroundColorSet = false
    backgroundColorArgb = 0
    opacitySet = false
    opacity = 1f
    borderWidths.fill(null)
    borderColors.fill(null)
    borderStyleCode = null
    borderRadii.fill(null)
    overflowCode = null
    boxShadows = null
    outlineWidth = null
    outlineStyleCode = null
    outlineColorArgb = null
    outlineOffset = null
    filters = null
    mixBlendModeCode = null
    hasTransform = false
    backfaceVisible = true
    elevation = null
    shadowColorArgb = null
  }

  private fun <T> resolveEdge(
    arr: Array<T?>,
    logical: Int,
    physical: Int,
    axis: Int,
    blockAxis: Int = -1,
  ): T? =
    arr[logical]
      ?: arr[physical]
      ?: arr[axis]
      ?: (if (blockAxis >= 0) arr[blockAxis] else null)
      ?: arr[EDGE_ALL]

  private fun resolveCorner(
    physical: Int,
    logical1: Int,
    logical2: Int,
  ): InlineLength? =
    borderRadii[logical1]
      ?: borderRadii[logical2]
      ?: borderRadii[physical]
      ?: borderRadii[RADIUS_ALL]

  /**
   * Builds the complete active inline visual snapshot for `CssPaint.setInlineSnapshot` resolved
   * against the current view dimensions (`widthDp`, `heightDp`) and writing direction (`isRtl`).
   */
  fun buildSnapshot(
    widthDp: Float,
    heightDp: Float,
    isRtl: Boolean,
    resolvedTransformMatrix3d: List<Float>? = null,
  ): Snapshot {
    if (!hasAnyInlineVisual) {
      return EMPTY_SNAPSHOT
    }
    val out = HashMap<Int, StyleValue>()
    var boundsDependent = false

    // Background color (explicit `'transparent'` -> `Rgba(0,0,0,0)` overrides CSS background-color).
    if (backgroundColorSet) {
      out[SID.BACKGROUND_COLOR] = argbToRgba(backgroundColorArgb)
    }

    // Opacity (explicit `style={{ opacity: 1 }}` overrides CSS `opacity`).
    if (opacitySet && opacity.isFinite()) {
      out[SID.OPACITY] = StyleValue.Number(opacity.coerceIn(0f, 1f))
    }

    // Border widths per physical side (top=0, right=1, bottom=2, left=3).
    val bwTop = resolveEdge(borderWidths, EDGE_BLOCK_START, EDGE_TOP, EDGE_VERTICAL, EDGE_BLOCK)
    val bwRight = resolveEdge(
      borderWidths,
      if (isRtl) EDGE_START else EDGE_END,
      EDGE_RIGHT,
      EDGE_HORIZONTAL,
    )
    val bwBottom = resolveEdge(borderWidths, EDGE_BLOCK_END, EDGE_BOTTOM, EDGE_VERTICAL, EDGE_BLOCK)
    val bwLeft = resolveEdge(
      borderWidths,
      if (isRtl) EDGE_END else EDGE_START,
      EDGE_LEFT,
      EDGE_HORIZONTAL,
    )
    val bwSides = arrayOf(bwTop, bwRight, bwBottom, bwLeft)
    val hasBorderW = BooleanArray(4)
    for (i in 0 until 4) {
      val w = bwSides[i]
      if (w != null && w.isFinite() && w >= 0f) {
        out[SID.BORDER_WIDTH.first + i] = StyleValue.Number(w)
        hasBorderW[i] = true
      }
    }

    // Border colors per physical side (explicit `0` / transparent overrides CSS border color).
    val bcTop = resolveEdge(borderColors, EDGE_BLOCK_START, EDGE_TOP, EDGE_VERTICAL, EDGE_BLOCK)
    val bcRight = resolveEdge(
      borderColors,
      if (isRtl) EDGE_START else EDGE_END,
      EDGE_RIGHT,
      EDGE_HORIZONTAL,
    )
    val bcBottom = resolveEdge(borderColors, EDGE_BLOCK_END, EDGE_BOTTOM, EDGE_VERTICAL, EDGE_BLOCK)
    val bcLeft = resolveEdge(
      borderColors,
      if (isRtl) EDGE_END else EDGE_START,
      EDGE_LEFT,
      EDGE_HORIZONTAL,
    )
    val bcSides = arrayOf(bcTop, bcRight, bcBottom, bcLeft)
    for (i in 0 until 4) {
      val c = bcSides[i]
      if (c != null) {
        out[SID.BORDER_COLOR.first + i] = argbToRgba(c)
      }
    }

    // Border styles (RN draws solid borders implicitly when borderWidth is set).
    val bsCode = borderStyleCode
    for (i in 0 until 4) {
      if (bsCode != null) {
        out[SID.BORDER_STYLE.first + i] = StyleValue.Keyword(bsCode)
      } else if (hasBorderW[i]) {
        out[SID.BORDER_STYLE.first + i] = StyleValue.Keyword(CssLineStyle.SOLID.code)
      }
    }

    // Border radii per physical corner (topLeft=0, topRight=1, bottomRight=2, bottomLeft=3).
    val brTopLeft = resolveCorner(
      RADIUS_TOP_LEFT,
      if (isRtl) RADIUS_TOP_END else RADIUS_TOP_START,
      if (isRtl) RADIUS_START_END else RADIUS_START_START,
    )
    val brTopRight = resolveCorner(
      RADIUS_TOP_RIGHT,
      if (isRtl) RADIUS_TOP_START else RADIUS_TOP_END,
      if (isRtl) RADIUS_START_START else RADIUS_START_END,
    )
    val brBottomRight = resolveCorner(
      RADIUS_BOTTOM_RIGHT,
      if (isRtl) RADIUS_BOTTOM_START else RADIUS_BOTTOM_END,
      if (isRtl) RADIUS_END_START else RADIUS_END_END,
    )
    val brBottomLeft = resolveCorner(
      RADIUS_BOTTOM_LEFT,
      if (isRtl) RADIUS_BOTTOM_END else RADIUS_BOTTOM_START,
      if (isRtl) RADIUS_END_END else RADIUS_END_START,
    )
    val brCorners = arrayOf(brTopLeft, brTopRight, brBottomRight, brBottomLeft)
    val minDim = max(0f, min(if (widthDp.isFinite()) widthDp else 0f, if (heightDp.isFinite()) heightDp else 0f))
    for (i in 0 until 4) {
      val r = brCorners[i] ?: continue
      if (!r.value.isFinite()) continue
      val pt = if (r.isPercent) {
        boundsDependent = true
        max(0f, (r.value / 100f) * minDim)
      } else {
        max(0f, r.value)
      }
      out[SID.BORDER_RADIUS.first + i] = StyleValue.Number(pt)
    }

    // Overflow (explicit `overflow: 'visible'` overrides CSS `overflow: hidden`).
    val ov = overflowCode
    if (ov != null) {
      out[SID.OVERFLOW] = StyleValue.Keyword(ov)
      out[SID.OVERFLOW_Y] = StyleValue.Keyword(ov)
    }

    // Box shadows.
    val shadows = boxShadows
    if (!shadows.isNullOrEmpty()) {
      val list = ArrayList<Shadow>(shadows.size)
      for (s in shadows) {
        val colorVal = s.argbColor?.let(::argbToRgba) ?: StyleValue.Rgba(0, 0, 0, 255)
        list.add(
          Shadow(
            x = if (s.offsetX.isFinite()) s.offsetX else 0f,
            y = if (s.offsetY.isFinite()) s.offsetY else 0f,
            blur = if (s.blurRadius.isFinite()) max(0f, s.blurRadius) else 0f,
            spread = if (s.spreadDistance.isFinite()) s.spreadDistance else 0f,
            inset = s.inset,
            color = colorVal,
          ),
        )
      }
      out[SID.BOX_SHADOW] = StyleValue.Shadows(list)
    }

    // Outline (explicit `outlineWidth: 0` overrides CSS outline width).
    val ow = outlineWidth
    if (ow != null && ow.isFinite() && ow >= 0f) {
      out[SID.OUTLINE_WIDTH] = StyleValue.Number(ow)
      if (ow > 0f || outlineStyleCode != null) {
        out[SID.OUTLINE_STYLE] = StyleValue.Keyword(outlineStyleCode ?: CssLineStyle.SOLID.code)
      }
    } else if (outlineStyleCode != null) {
      out[SID.OUTLINE_STYLE] = StyleValue.Keyword(outlineStyleCode!!)
    }
    val oc = outlineColorArgb
    if (oc != null) {
      out[SID.OUTLINE_COLOR] = argbToRgba(oc)
    }
    val oo = outlineOffset
    if (oo != null && oo.isFinite()) {
      out[SID.OUTLINE_OFFSET] = StyleValue.Number(oo)
    }

    // Transform (`matrix3d` resolved against current view bounds and `transformOrigin`).
    if (hasTransform) {
      boundsDependent = true
      if (resolvedTransformMatrix3d != null && resolvedTransformMatrix3d.size == 16) {
        out[SID.TRANSFORM] = StyleValue.Transform3(
          listOf(Transform3Function(CssTransform3Op.MATRIX3D, resolvedTransformMatrix3d)),
        )
      }
    }

    // Filter (forward all ops so unsupported ops emit a single `CssPaint.report` warning and
    // inline `filter` always suppresses normal CSS `filter`).
    val fl = filters
    if (!fl.isNullOrEmpty()) {
      val list = ArrayList<Filter>(fl.size)
      for (f in fl) {
        when (f) {
          is InlineFilter.Amount -> list.add(Filter.Amount(f.op, f.value))
          is InlineFilter.DropShadow -> {
            val colorVal = f.argbColor?.let(::argbToRgba) ?: StyleValue.Rgba(0, 0, 0, 255)
            list.add(
              Filter.DropShadow(
                x = if (f.offsetX.isFinite()) f.offsetX else 0f,
                y = if (f.offsetY.isFinite()) f.offsetY else 0f,
                blur = max(0f, (if (f.standardDeviation.isFinite()) f.standardDeviation else 0f) * 2f),
                color = colorVal,
              ),
            )
          }
        }
      }
      out[SID.FILTER] = StyleValue.Filters(list)
    }

    // Mix blend mode (explicit `mixBlendMode: 'normal'` overrides CSS blend mode).
    val bm = mixBlendModeCode
    if (bm != null) {
      out[SID.MIX_BLEND_MODE] = StyleValue.Keyword(bm)
    }

    return Snapshot(out, boundsDependent)
  }

  /**
   * Resets and hydrates this inline state from a compact little-endian baseline visual buffer
   * encoded from C++ `CommittedNodeState::baselineProps` (`ViewProps`) on `NO -> YES` CssPaint
   * handoff.
   */
  fun hydrateFromBaselineBuffer(buf: ByteBuffer) {
    reset()
    InlineBaselineCodec.decodeInto(buf, this)
  }
}

/**
 * Compact little-endian binary codec shared between `NucRnAndroidRuntime.cpp` and Kotlin
 * `CssInlinePropsState` for hydrating true author inline visual properties from C++ `baselineProps`
 * when a `CssViewGroup` transitions `NativePaint -> CssPaint` (or mounts directly in `CssPaint`).
 */
internal object InlineBaselineCodec {
  const val TAG_BACKGROUND_COLOR = 1
  const val TAG_OPACITY = 2
  const val TAG_BORDER_WIDTH = 3
  const val TAG_BORDER_COLOR = 4
  const val TAG_BORDER_STYLE = 5
  const val TAG_BORDER_RADIUS = 6
  const val TAG_OVERFLOW = 7
  const val TAG_BOX_SHADOWS = 8
  const val TAG_OUTLINE_WIDTH = 9
  const val TAG_OUTLINE_STYLE = 10
  const val TAG_OUTLINE_COLOR = 11
  const val TAG_OUTLINE_OFFSET = 12
  const val TAG_FILTERS = 13
  const val TAG_MIX_BLEND_MODE = 14
  const val TAG_BACKFACE_VISIBILITY = 15
  const val TAG_ELEVATION = 16
  const val TAG_SHADOW_COLOR = 17
  const val TAG_HAS_TRANSFORM = 18

  const val FILTER_KIND_AMOUNT = 0
  const val FILTER_KIND_DROP_SHADOW = 1

  fun decodeInto(rawBuf: ByteBuffer, target: CssInlinePropsState) {
    val buf = rawBuf.duplicate().order(ByteOrder.LITTLE_ENDIAN)
    while (buf.hasRemaining()) {
      when (buf.get().toInt() and 0xFF) {
        TAG_BACKGROUND_COLOR -> {
          if (buf.remaining() < 4) return
          target.backgroundColorSet = true
          target.backgroundColorArgb = buf.int
        }
        TAG_OPACITY -> {
          if (buf.remaining() < 4) return
          target.opacitySet = true
          target.opacity = buf.float
        }
        TAG_BORDER_WIDTH -> {
          if (buf.remaining() < 5) return
          val slot = buf.get().toInt() and 0xFF
          val width = buf.float
          if (slot in 0 until CssInlinePropsState.EDGE_COUNT) {
            target.borderWidths[slot] = width
          }
        }
        TAG_BORDER_COLOR -> {
          if (buf.remaining() < 5) return
          val slot = buf.get().toInt() and 0xFF
          val argb = buf.int
          if (slot in 0 until CssInlinePropsState.EDGE_COUNT) {
            target.borderColors[slot] = argb
          }
        }
        TAG_BORDER_STYLE -> {
          if (buf.remaining() < 1) return
          target.borderStyleCode = buf.get().toInt() and 0xFF
        }
        TAG_BORDER_RADIUS -> {
          if (buf.remaining() < 6) return
          val slot = buf.get().toInt() and 0xFF
          val isPercent = (buf.get().toInt() and 0xFF) != 0
          val value = buf.float
          if (slot in 0 until CssInlinePropsState.RADIUS_COUNT) {
            target.borderRadii[slot] = InlineLength(value, isPercent)
          }
        }
        TAG_OVERFLOW -> {
          if (buf.remaining() < 1) return
          target.overflowCode = buf.get().toInt() and 0xFF
        }
        TAG_BOX_SHADOWS -> {
          if (buf.remaining() < 1) return
          val count = buf.get().toInt() and 0xFF
          val list = ArrayList<InlineBoxShadow>(count)
          for (i in 0 until count) {
            if (buf.remaining() < 22) return
            val ox = buf.float
            val oy = buf.float
            val blur = buf.float
            val spread = buf.float
            val inset = (buf.get().toInt() and 0xFF) != 0
            val hasColor = (buf.get().toInt() and 0xFF) != 0
            val argb = buf.int
            list.add(InlineBoxShadow(ox, oy, blur, spread, inset, if (hasColor) argb else null))
          }
          if (list.isNotEmpty()) {
            target.boxShadows = list
          }
        }
        TAG_OUTLINE_WIDTH -> {
          if (buf.remaining() < 4) return
          target.outlineWidth = buf.float
        }
        TAG_OUTLINE_STYLE -> {
          if (buf.remaining() < 1) return
          target.outlineStyleCode = buf.get().toInt() and 0xFF
        }
        TAG_OUTLINE_COLOR -> {
          if (buf.remaining() < 4) return
          target.outlineColorArgb = buf.int
        }
        TAG_OUTLINE_OFFSET -> {
          if (buf.remaining() < 4) return
          target.outlineOffset = buf.float
        }
        TAG_FILTERS -> {
          if (buf.remaining() < 1) return
          val count = buf.get().toInt() and 0xFF
          val list = ArrayList<InlineFilter>(count)
          for (i in 0 until count) {
            if (buf.remaining() < 1) return
            when (buf.get().toInt() and 0xFF) {
              FILTER_KIND_AMOUNT -> {
                if (buf.remaining() < 5) return
                val opCode = buf.get().toInt() and 0xFF
                val amount = buf.float
                val op = CssFilterOp.fromCode(opCode)
                if (op != null) {
                  list.add(InlineFilter.Amount(op, amount))
                }
              }
              FILTER_KIND_DROP_SHADOW -> {
                if (buf.remaining() < 17) return
                val ox = buf.float
                val oy = buf.float
                val stdDev = buf.float
                val hasColor = (buf.get().toInt() and 0xFF) != 0
                val argb = buf.int
                list.add(InlineFilter.DropShadow(ox, oy, stdDev, if (hasColor) argb else null))
              }
              else -> return
            }
          }
          if (list.isNotEmpty()) {
            target.filters = list
          }
        }
        TAG_MIX_BLEND_MODE -> {
          if (buf.remaining() < 1) return
          target.mixBlendModeCode = buf.get().toInt() and 0xFF
        }
        TAG_BACKFACE_VISIBILITY -> {
          if (buf.remaining() < 1) return
          target.backfaceVisible = (buf.get().toInt() and 0xFF) == 0
        }
        TAG_ELEVATION -> {
          if (buf.remaining() < 4) return
          target.elevation = buf.float
        }
        TAG_SHADOW_COLOR -> {
          if (buf.remaining() < 4) return
          target.shadowColorArgb = buf.int
        }
        TAG_HAS_TRANSFORM -> {
          target.hasTransform = true
        }
        else -> return
      }
    }
  }
}

/**
 * Whether `CssViewManager` should track incoming visual props into `CssViewGroup.inlineProps`.
 * While `hasCssPaint == false` (`NativePaint` mode), incoming `ReactStylesDiffMap` carries CSS
 * values written by `NucRnPropsFastPath`; skipping tracking avoids allocating `CssInlinePropsState`
 * and prevents CSS visuals from leaking into inline override state on `NativePaint -> CssPaint`.
 */
internal fun shouldTrackInlineVisualProp(hasCssPaint: Boolean): Boolean = hasCssPaint

/**
 * The value `ColorPropConverter.getColor` reads from a color prop's `Dynamic`: a `Double` for an ARGB number, a
 * `ReadableMap` for a platform color, `null` otherwise. `getColor` gives its default for any other object, the
 * `Dynamic` itself included, without an error, so a prop passed to it unwrapped reads as the default color.
 * [typeName] is the name of the `Dynamic`'s `ReadableType`.
 */
internal fun colorPropValue(typeName: String, asDouble: () -> Double, asMap: () -> Any?): Any? =
  when (typeName) {
    "Number" -> asDouble()
    "Map" -> asMap()
    else -> null
  }

/**
 * Pure-Kotlin mirror of `CssViewGroup`'s `NativePaint <-> CssPaint` inline-prop handoff lifecycle
 * for deterministic JVM unit testing of allocation avoidance and CSS-vs-inline isolation.
 */
internal class CssPaintOwnershipTracker {
  var hasCssPaint: Boolean = false
    private set
  var inlinePropsOrNull: CssInlinePropsState? = null
    private set

  fun onVisualPropUpdate(mutate: (CssInlinePropsState) -> Unit) {
    if (!shouldTrackInlineVisualProp(hasCssPaint)) return
    val ip = inlinePropsOrNull ?: CssInlinePropsState().also { inlinePropsOrNull = it }
    mutate(ip)
  }

  fun onEnterCssPaint(baselineInlineBuffer: ByteBuffer?) {
    hasCssPaint = true
    if (baselineInlineBuffer != null && baselineInlineBuffer.hasRemaining()) {
      val ip = inlinePropsOrNull ?: CssInlinePropsState().also { inlinePropsOrNull = it }
      ip.hydrateFromBaselineBuffer(baselineInlineBuffer)
    } else {
      inlinePropsOrNull?.reset()
      inlinePropsOrNull = null
    }
  }

  fun onExitCssPaint(): CssInlinePropsState? {
    hasCssPaint = false
    val restored = inlinePropsOrNull
    inlinePropsOrNull = null
    return restored
  }

  fun resetForRecycle() {
    hasCssPaint = false
    inlinePropsOrNull = null
  }
}

/**
 * Tracks whether `CssViewManager.updateState` is executing inside `ViewManager.createViewInstance`
 * (UI thread only) so preallocated `CssViewGroup` instances receiving a post-commit
 * `UpdateStateMountItem` (which passes non-null `viewState.currentProps` in RN 0.88+) are never
 * mistaken for freshly created views that already received committed props.
 */
internal class CssViewCreateScope {
  var inCreateView: Boolean = false
    private set

  inline fun <T> runCreateView(block: () -> T): T {
    val prev = inCreateView
    inCreateView = true
    return try {
      block()
    } finally {
      inCreateView = prev
    }
  }

  /**
   * Returns `true` only when `updateState` runs inside `ViewManager.createViewInstance`
   * (`inCreateView == true`) with non-null initial props AND post-commit `CssViewState`
   * (`stateInitialized == true`). Callers update the view's skip flag only while `inCreateView`
   * holds so a same-batch Insert `UpdateStateMountItem` does not clear it before `didMountItems`.
   */
  fun computeCreatedWithCommittedProps(
    hasInitialProps: Boolean,
    stateInitialized: Boolean,
  ): Boolean = inCreateView && hasInitialProps && stateInitialized
}

/**
 * Handles `CssViewManager.updateState` when `stateWrapper == null` (lazy passthrough state or
 * teardown back to null state): clears `createdWithCommittedProps` during create, resets active
 * `CssPaint` back to the native RN layer, and resets monotonic paint/motion revisions to `0L` so
 * a subsequent re-delivery with the same `paintRev` / `motionRev` is never discarded.
 */
internal inline fun handleNullCssViewState(
  inCreateView: Boolean,
  hasCssPaint: Boolean,
  clearCreatedWithCommittedProps: () -> Unit,
  resetCssPaint: () -> Unit,
  resetRevisions: () -> Unit,
) {
  if (inCreateView) {
    clearCreatedWithCommittedProps()
  }
  if (hasCssPaint) {
    resetCssPaint()
  }
  resetRevisions()
}

/**
 * One-time reflective lookup for `SurfaceMountingManager.updatePropsSynchronously(int, ReadableMap)`
 * (added in RN 0.83; absent in RN 0.82, which falls back to
 * `FabricUIManager.synchronouslyUpdateViewOnUIThread`). Using `Method` keeps Kotlin bytecode
 * compile-compatible with RN 0.82 (`minSdk 24`, no `MethodHandle`).
 */
internal fun findPublicMethod(
  clazz: Class<*>,
  methodName: String,
  vararg paramTypes: Class<*>,
): Method? =
  try {
    clazz.getMethod(methodName, *paramTypes).apply { isAccessible = true }
  } catch (_: Throwable) {
    null
  }

/**
 * Whether a `CssViewGroup` should report platform-owned clipping to `CssPaintHost.clipsToBounds`.
 * When `hasCssPaint` is `true`, inline `overflow` flows through `InlineCascade` instead of
 * `BoxStyle.platformClips`, preventing `platformClips` from permanently sticking `true` after
 * inline `overflow: 'hidden'` is later removed.
 */
internal fun shouldReportPlatformClipsToBounds(
  hasCssPaint: Boolean,
  inlineClipsContent: Boolean,
): Boolean = !hasCssPaint && inlineClipsContent

/**
 * Bridges React Native's `LifecycleEventListener` to `MotionLifecycleGate`: when the host
 * Activity is already `RESUMED` at attachment time, invokes `onStart()` synchronously (resuming
 * any schedule previously paused by an earlier host pause/destroy, without delaying frame 1 for
 * RN's asynchronously posted `onHostResume()`), while swallowing that redundant async
 * `onHostResume()` so `onStart()` does not fire twice.
 */
internal class RnLifecycleRelay(
  alreadyResumed: Boolean,
  beforeAttach: () -> Unit,
  private val onStart: () -> Unit,
  private val onStop: () -> Unit,
) {
  var pausedByHost: Boolean = !alreadyResumed
    private set

  init {
    if (alreadyResumed) {
      onStart()
    } else {
      beforeAttach()
    }
  }

  fun onHostResume() {
    if (!pausedByHost) return
    pausedByHost = false
    onStart()
  }

  fun onHostPause() {
    if (pausedByHost) return
    pausedByHost = true
    onStop()
  }

  fun onHostDestroy() {
    if (!pausedByHost) {
      pausedByHost = true
      onStop()
    }
  }
}

/**
 * Coordinates `Application.onConfigurationChanged` (`NucAndroidEnvironmentObserver`) and per-view
 * `CssViewGroup.onConfigurationChanged` bursts so `CssPaint.traitsChanged()` (which invalidates
 * `Colors.cache` once) runs strictly once per configuration change and never reads stale colors.
 *
 * UI-thread only.
 */
internal class ConfigTraitsCoalescer(
  private val postFlush: (Runnable) -> Unit,
  private val cancelFlush: (Runnable) -> Unit,
  private val onFlush: () -> Unit,
) {
  private var pending = false
  private var hasLastUiMode = false
  private var lastUiMode = 0
  private var flushedFromObserverInCurrentPass = false

  private val flushRunnable = Runnable {
    flushedFromObserverInCurrentPass = false
    if (!pending) return@Runnable
    pending = false
    onFlush()
  }

  private val clearObserverFlagRunnable = Runnable {
    flushedFromObserverInCurrentPass = false
  }

  /** Called by `NucAndroidEnvironmentObserver.onConfigurationChanged` on the UI thread. */
  fun onObserverConfigChanged(uiModeNightMask: Int) {
    if (pending) {
      pending = false
      cancelFlush(flushRunnable)
    }
    hasLastUiMode = true
    lastUiMode = uiModeNightMask
    flushedFromObserverInCurrentPass = true
    cancelFlush(clearObserverFlagRunnable)
    postFlush(clearObserverFlagRunnable)
    onFlush()
  }

  /** Called by `CssViewGroup.onConfigurationChanged` on the UI thread when `paint.needsTraits`. */
  fun onViewConfigChanged(uiModeNightMask: Int, observerActive: Boolean) {
    if (observerActive && flushedFromObserverInCurrentPass && hasLastUiMode && lastUiMode == uiModeNightMask) {
      return
    }
    hasLastUiMode = true
    lastUiMode = uiModeNightMask
    if (!pending) {
      pending = true
      postFlush(flushRunnable)
    }
  }
}
