// `::placeholder` of a text field on Android (the engine's style 194, a record of the part's own styles): NitroUI's
// `TextInput` is an `EditText` whose hint is its `placeholder` prop. The color (times `opacity`) is the hint's text
// color; the font (size, weight, style, family) a span over the hint's text, set again when NitroUI sets the hint
// (the engine's `text_changed`). Only what the part's rules declare: the platform's hint color and font otherwise.
// Not applied: `letter-spacing`, `line-height`, decorations and `text-transform` of the placeholder (reported).

package com.margelo.nitro.css

import android.content.res.ColorStateList
import android.graphics.Color
import android.os.Build
import android.text.SpannableString
import android.text.Spanned
import android.text.style.AbsoluteSizeSpan
import android.text.style.TypefaceSpan
import android.widget.EditText
import com.margelo.nitro.css.paint.SID
import com.margelo.nitro.css.paint.StyleRecord
import com.margelo.nitro.css.paint.StyleValue
import kotlin.math.roundToInt

internal class PlaceholderStyle {
  private var records: List<StyleRecord> = emptyList()
  /** The field's own hint colors before the first placeholder color. */
  private var platformColors: ColorStateList? = null
  /** The hint this set last: NitroUI's own hint is a new one. */
  private var applied: CharSequence? = null

  fun set(value: StyleValue, view: EditText) {
    records = (value as? StyleValue.Records)?.records ?: emptyList()
    apply(view)
  }

  fun apply(view: EditText) {
    val values = records.associate { it.id to it.value }
    for (id in values.keys) {
      if (id !in setOf(SID.COLOR, SID.OPACITY, SID.FONT_SIZE, SID.FONT_WEIGHT, SID.FONT_STYLE, SID.FONT_FAMILY)) {
        CssPaint.report("::placeholder takes color, opacity and the font on Android; style #$id isn't applied")
      }
    }
    // The color, times `opacity`.
    val traits = Colors.traits(view)
    val color = values[SID.COLOR]?.let { Colors.color(it, traits) }
    val opacity = (values[SID.OPACITY] as? StyleValue.Number)?.value
    if (color != null || opacity != null) {
      if (platformColors == null) platformColors = view.hintTextColors
      val base = color ?: platformColors?.defaultColor ?: view.currentHintTextColor
      val alpha = (Color.alpha(base) * (opacity ?: 1f)).roundToInt().coerceIn(0, 255)
      view.setHintTextColor((base and 0x00ffffff) or (alpha shl 24))
    } else {
      platformColors?.let { view.setHintTextColor(it) }
      platformColors = null
    }
    // The font, as spans over the hint's text.
    val hint = view.hint ?: return
    if (hint === applied) return
    val font = listOf(SID.FONT_SIZE, SID.FONT_WEIGHT, SID.FONT_STYLE, SID.FONT_FAMILY).any { values.containsKey(it) }
    val text = hint.toString()
    if (!font) {
      if (hint is Spanned && applied != null) view.hint = text
      applied = null
      return
    }
    val spanned = SpannableString(text)
    val density = view.resources.displayMetrics.density
    (values[SID.FONT_SIZE] as? StyleValue.Number)?.let {
      spanned.setSpan(AbsoluteSizeSpan((it.value * density).roundToInt(), false), 0, text.length, Spanned.SPAN_INCLUSIVE_INCLUSIVE)
    }
    if (Build.VERSION.SDK_INT >= 28 && values.keys.any { it == SID.FONT_WEIGHT || it == SID.FONT_STYLE || it == SID.FONT_FAMILY }) {
      val face = LabelText().also { t -> for ((id, v) in values) t.set(id, v) }.typeface(view.typeface)
      spanned.setSpan(TypefaceSpan(face), 0, text.length, Spanned.SPAN_INCLUSIVE_INCLUSIVE)
    }
    applied = spanned
    view.hint = spanned
  }
}
