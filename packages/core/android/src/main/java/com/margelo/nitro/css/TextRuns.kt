package com.margelo.nitro.css

import android.graphics.Typeface
import android.os.Build
import android.text.TextPaint
import android.text.style.MetricAffectingSpan
import com.margelo.nitro.css.paint.StyleRecord

/**
 * Styled runs inside a text (nested texts) on a `TextView`: the engine's `-nuc-runs` value, laid over ranges of the
 * label's string by [LabelText]. The logic of `ios/Paint/TextRuns.swift`.
 *
 * A run is an inline box as far as a spanned string can draw it: per range its color, typeface (through the same
 * [FontResolve] as the text's own), size, letter spacing, features and variations, `text-transform`, underline and
 * line-through, a background and an opacity. The paragraph's own styles are the text's. docs/TEXT.md.
 */
internal class TextRuns(
  /** Bit 1: the text takes touches for its runs. */
  val flags: Int,
  /** Style codes a run declares that a run doesn't take. */
  val dropped: List<Int>,
  val spans: List<Span>,
) {
  /** `[start, end)` in UTF-16 units of the source string (before `text-transform`). */
  class Span(val start: Int, val end: Int, val styles: List<StyleRecord>)

  val takesTouches: Boolean get() = flags and 1 != 0
  val isEmpty: Boolean get() = flags == 0 && spans.isEmpty() && dropped.isEmpty()

  /** Tells, once each in a debug build, what a run declares and doesn't take. */
  fun reportDropped() {
    for (code in dropped) {
      val name = names[code]?.let { "`$it`" } ?: "a property (style $code)"
      CssPaint.report("$name on a nested Text does nothing: a run inside a text takes text styles only (docs/TEXT.md)")
    }
  }

  private companion object {
    val names: Map<Int, String> =
      mapOf(
        0 to "display", 1 to "position", 13 to "width", 14 to "height", 20 to "padding", 21 to "padding",
        22 to "padding", 23 to "padding", 24 to "margin", 25 to "margin", 26 to "margin", 27 to "margin",
        41 to "border", 42 to "border", 43 to "border", 44 to "border", 49 to "border-radius", 50 to "border-radius",
        51 to "border-radius", 52 to "border-radius", 55 to "text-align", 56 to "line-clamp", 59 to "transform",
        60 to "transition", 66 to "line-height", 76 to "box-shadow", 103 to "text-shadow", 114 to "white-space",
        117 to "text-overflow", 118 to "text-indent", 119 to "text-underline-offset",
        120 to "text-decoration-thickness", 171 to "animation",
      )
  }
}

/**
 * What a run changes of the label's paint, over its range. A value the run doesn't set stays the label's own
 * (`null` here).
 */
internal class CssRunSpan(
  val color: Int?,
  val sizePx: Float?,
  val typeface: Typeface?,
  /** In em of the run's size, as `TextPaint.letterSpacing`. */
  val letterSpacing: Float?,
  val features: String?,
  val variations: String?,
  val underline: Boolean?,
  val strike: Boolean?,
  val underlineColor: Int?,
  val background: Int?,
) : MetricAffectingSpan() {
  override fun updateMeasureState(paint: TextPaint) = metrics(paint)

  override fun updateDrawState(paint: TextPaint) {
    metrics(paint)
    color?.let { paint.color = it }
    background?.let { paint.bgColor = it }
    underline?.let { paint.isUnderlineText = it }
    strike?.let { paint.isStrikeThruText = it }
    if (underlineColor != null && underline == true && Build.VERSION.SDK_INT >= 29) {
      // As `LabelText.CssUnderline`: the paint's own underline beside its flag, in a color of its own, as thick as
      // the font's. `getUnderlineThickness()` and not `underlineThickness`: in Kotlin that name is the TextPaint's
      // public field (the custom line's thickness, 0 until set), and a line of thickness 0 isn't drawn.
      val thickness = paint.getUnderlineThickness()
      paint.isUnderlineText = false
      paint.underlineColor = underlineColor
      paint.underlineThickness = thickness
    }
  }

  private fun metrics(paint: TextPaint) {
    sizePx?.let { paint.textSize = it }
    typeface?.let { paint.typeface = it }
    letterSpacing?.let { paint.letterSpacing = it }
    features?.let { paint.fontFeatureSettings = it }
    if (variations != null && Build.VERSION.SDK_INT >= 26) paint.fontVariationSettings = variations
  }
}
