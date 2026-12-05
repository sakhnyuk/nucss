// The decoration lines a TextView's paint flags can't draw (CSS Text Decoration 4): with `text-decoration-thickness`,
// `text-underline-offset` or an overline, the painter draws every line of the text itself, a drawable in the
// view's overlay over the text, from the lines of the view's own `Layout` (read at each draw, so it follows the text
// and the size). As on iOS (ios/Paint/Decorations.swift):
//
// - underline: its top `text-underline-offset` below the baseline (`auto`: the font's underline position),
//   `text-decoration-thickness` thick (`auto` / `from-font`: the font's underline thickness, API 29, else size / 18);
// - line-through: centered half the x-height above the baseline; overline: at the top of the font's ascent;
// - each line's width without trailing spaces; the color `text-decoration-color`, else the text's.
//   `dashed`, `dotted` as a dash pattern; `double` as two lines a thickness apart; `wavy` solid.

package com.margelo.nitro.css

import android.graphics.Canvas
import android.graphics.ColorFilter
import android.graphics.DashPathEffect
import android.graphics.Paint
import android.graphics.PixelFormat
import android.graphics.Rect
import android.graphics.drawable.Drawable
import android.os.Build
import android.widget.TextView
import java.lang.ref.WeakReference

internal class DecorationLines(view: TextView) : Drawable() {
  private val owner = WeakReference(view)
  /** `text-decoration-line` bits: underline 1, line-through 2, overline 4. */
  var line = 0
  /** `text-decoration-style`: solid 0, double 1, dotted 2, dashed 3, wavy 4. */
  var style = 0
  var color = 0
  /** In px; `null`: the font's. */
  var thicknessPx: Float? = null
  /** In px below the baseline; `null`: the font's. */
  var offsetPx: Float? = null
  private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
  private val bounds0 = Rect()

  override fun draw(canvas: Canvas) {
    val view = owner.get() ?: return
    val layout = view.layout ?: return
    val tp = view.paint
    // The font's thickness: `getUnderlineThickness()`. In Kotlin `tp.underlineThickness` is the TextPaint's public
    // field (a custom underline's thickness, 0 unless one is set), and a bar of thickness 0 isn't drawn.
    val thickness = thicknessPx ?: if (Build.VERSION.SDK_INT >= 29) tp.getUnderlineThickness() else tp.textSize / 18f
    val offset = offsetPx ?: if (Build.VERSION.SDK_INT >= 29) tp.underlinePosition - thickness / 2 else tp.textSize / 9f
    val fm = tp.fontMetrics
    tp.getTextBounds("x", 0, 1, bounds0)
    val xHeight = bounds0.height().toFloat()
    paint.color = color
    val dashed = style == 2 || style == 3
    paint.style = if (dashed) Paint.Style.STROKE else Paint.Style.FILL
    paint.strokeWidth = thickness
    paint.pathEffect = when (style) {
      2 -> DashPathEffect(floatArrayOf(thickness, thickness), 0f)
      3 -> DashPathEffect(floatArrayOf(thickness * 3, thickness * 2), 0f)
      else -> null
    }
    val left0 = view.compoundPaddingLeft.toFloat()
    val top0 = view.extendedPaddingTop.toFloat()
    val text = layout.text
    for (i in 0 until layout.lineCount) {
      var end = layout.getLineEnd(i)
      val start = layout.getLineStart(i)
      while (end > start && text[end - 1].isWhitespace()) end--
      if (end <= start) continue
      val x0 = left0 + layout.getPrimaryHorizontal(start).coerceAtMost(layout.getLineMax(i) + layout.getLineLeft(i))
      val x1 = left0 + layout.getPrimaryHorizontal(end).let { if (it <= x0 - left0) layout.getLineRight(i) else it }
      val (from, to) = if (x1 < x0) x1 to x0 else x0 to x1
      val baseline = top0 + layout.getLineBaseline(i)
      fun bar(y: Float) {
        for (k in 0 until if (style == 1) 2 else 1) {
          val top = y + k * thickness * 2
          if (dashed) canvas.drawLine(from, top + thickness / 2, to, top + thickness / 2, paint)
          else canvas.drawRect(from, top, to, top + thickness, paint)
        }
      }
      if (line and 1 != 0) bar(baseline + offset)
      if (line and 2 != 0) bar(baseline - xHeight / 2 - thickness / 2)
      if (line and 4 != 0) bar(baseline + fm.ascent)
    }
  }

  override fun setAlpha(alpha: Int) {}

  override fun setColorFilter(colorFilter: ColorFilter?) {}

  @Deprecated("Deprecated in Java")
  override fun getOpacity(): Int = PixelFormat.TRANSLUCENT
}
