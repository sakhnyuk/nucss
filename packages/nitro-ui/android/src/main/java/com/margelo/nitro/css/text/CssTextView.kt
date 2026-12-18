// Copied from NitroUI (MIT, Margelo), packages/nitro-ui-renderer/android/src/main/java/com/margelo/nitro/renderer at
// 15814d51d052: `ParagraphTextView` of HybridLabel.kt, `textMeasure` of TextMeasurement.kt and TextLineHeightSpan.kt,
// with the alignment type renamed. They are private or internal to NitroUI. See docs/internals/NITRO-UI.md, "Copied code".
// NitroUI is Copyright (c) 2026 Margelo, MIT: the licence is in this package's THIRD-PARTY-NOTICES.md.

package com.margelo.nitro.css.text

import android.content.Context
import android.graphics.Paint
import android.text.Layout
import android.text.style.LineHeightSpan
import android.view.Gravity
import android.view.View
import android.widget.TextView
import com.margelo.nitro.css.CssTextAlignment
import com.margelo.nitro.renderer.LayoutNode
import com.nucss.paint.CssTextDirectionHost
import com.nucss.paint.ViewPaint
import kotlin.math.ceil

/** The `TextView` of a text with runs (`HybridCssRichText`): NitroUI's `ParagraphTextView`. */
internal class CssTextView(context: Context) : TextView(context), CssTextDirectionHost {
  /** Direct reference to this view's [ViewPaint], avoiding `WeakHashMap` lookups on the hot path. */
  override var viewPaint: ViewPaint? = null

  private val defaultGravity = gravity and Gravity.RELATIVE_HORIZONTAL_GRAVITY_MASK
  private val defaultAlignment = textAlignment

  var paragraphAlignment: CssTextAlignment? = null
    set(value) {
      field = value
      // TextView resolves textAlignment to GRAVITY in apps without Android RTL support.
      textAlignment = if (value == null) defaultAlignment else View.TEXT_ALIGNMENT_GRAVITY
      justificationMode =
        if (value == CssTextAlignment.JUSTIFY) Layout.JUSTIFICATION_MODE_INTER_WORD else Layout.JUSTIFICATION_MODE_NONE
      updateHorizontalGravity(layoutDirection)
    }

  /**
   * Explicit CSS `direction` (`View.TEXT_DIRECTION_RTL` / `View.TEXT_DIRECTION_LTR`), or `null` to
   * inherit the platform default. Overrides [getTextDirection] so `TextView.getTextDirectionHeuristic()`
   * respects CSS `direction` even in apps without `android:supportsRtl="true"`.
   */
  override var cssTextDirection: Int? = null
    set(value) {
      if (field == value) return
      field = value
      textDirection = value ?: View.TEXT_DIRECTION_INHERIT
      // Force `TextView` to rebuild its `Layout` with the updated heuristic even when
      // `View.resolveTextDirection()` suppresses `onRtlPropertiesChanged` in RTL-compat mode.
      if (layout != null) text = text
      requestLayout()
      invalidate()
    }

  override fun getTextDirection(): Int = cssTextDirection ?: super.getTextDirection()

  override fun onRtlPropertiesChanged(layoutDirection: Int) {
    super.onRtlPropertiesChanged(layoutDirection)
    if (paragraphAlignment != null) updateHorizontalGravity(layoutDirection)
  }

  private fun updateHorizontalGravity(direction: Int) {
    val rtl = direction == View.LAYOUT_DIRECTION_RTL
    val horizontal =
      when (paragraphAlignment) {
        CssTextAlignment.START -> if (rtl) Gravity.RIGHT else Gravity.LEFT
        CssTextAlignment.CENTER -> Gravity.CENTER_HORIZONTAL
        CssTextAlignment.END -> if (rtl) Gravity.LEFT else Gravity.RIGHT
        CssTextAlignment.JUSTIFY -> if (rtl) Gravity.RIGHT else Gravity.LEFT
        null -> defaultGravity
      }
    val aligned = (gravity and Gravity.RELATIVE_HORIZONTAL_GRAVITY_MASK.inv()) or horizontal
    if (gravity != aligned) gravity = aligned
  }
}

/** NitroUI's measure function of a label: the `TextView`'s own measure, without its padding. */
internal fun cssTextMeasure(label: TextView): LayoutNode.Measure =
  LayoutNode.Measure { width, widthMode, height, heightMode ->
    val density = label.resources.displayMetrics.density
    val widthSpec = measureSpec(width, widthMode, density)
    val heightSpec = measureSpec(height, heightMode, density)
    // The layout engine measures the content box. Padding is applied later for drawing.
    val left = label.paddingLeft
    val top = label.paddingTop
    val right = label.paddingRight
    val bottom = label.paddingBottom
    label.setPadding(0, 0, 0, 0)
    label.measure(widthSpec, heightSpec)
    val measuredWidth = label.measuredWidth / density
    val measuredHeight = label.measuredHeight / density
    label.setPadding(left, top, right, bottom)
    LayoutNode.measuredSize(measuredWidth, measuredHeight)
  }

private fun measureSpec(value: Float, mode: Int, density: Float): Int {
  val pixels = if (mode == LayoutNode.MEASURE_UNDEFINED) 0 else ceil(value * density).toInt().coerceAtLeast(0)
  val androidMode =
    when (mode) {
      LayoutNode.MEASURE_UNDEFINED -> View.MeasureSpec.UNSPECIFIED
      LayoutNode.MEASURE_EXACTLY -> View.MeasureSpec.EXACTLY
      else -> View.MeasureSpec.AT_MOST
    }
  return View.MeasureSpec.makeMeasureSpec(pixels, androidMode)
}

/** Gives each line its requested height, including the first and last line of a paragraph. */
internal class CssPropLineHeightSpan(val pixels: Int) : LineHeightSpan {
  override fun chooseHeight(
    text: CharSequence,
    start: Int,
    end: Int,
    spanStartVertical: Int,
    lineVertical: Int,
    metrics: Paint.FontMetricsInt,
  ) {
    val intrinsicHeight = metrics.descent - metrics.ascent
    val leading = pixels - intrinsicHeight
    val above = ceil(leading / 2.0).toInt()
    metrics.ascent -= above
    metrics.descent += leading - above
    if (start == 0) metrics.top = metrics.ascent
    if (end == text.length) metrics.bottom = metrics.descent
  }
}
