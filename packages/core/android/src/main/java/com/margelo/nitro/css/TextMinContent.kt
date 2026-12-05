package com.margelo.nitro.css

import android.text.Layout
import android.widget.TextView
import java.text.BreakIterator
import kotlin.math.ceil

/**
 * A text's min-content width for the engine: the width of its widest unbreakable run (CSS Text 3
 * §5: no line break opportunity inside it, found by the Unicode line breaking rules through
 * [BreakIterator.getLineInstance]), measured with the text's own spans and paint, its trailing white
 * space left out (it hangs, §4.1.2). NitroUI's measure contract can only ask for a size in a given
 * space. The logic of `ios/TextMinContent.swift`.
 */
internal object TextMinContent {
  /** The widest unbreakable run of the label's text, in dp. */
  fun width(label: TextView): Float {
    val text: CharSequence = label.text ?: return 0f
    if (text.isEmpty()) return 0f
    val paint = label.paint
    val breaks = BreakIterator.getLineInstance()
    breaks.setText(text.toString())
    var widest = 0f
    var start = breaks.first()
    var end = breaks.next()
    while (end != BreakIterator.DONE) {
      var last = end
      // Trailing white space hangs: it takes no room at the end of a line.
      while (last > start && Character.isWhitespace(text[last - 1])) last--
      if (last > start) widest = maxOf(widest, Layout.getDesiredWidth(text, start, last, paint))
      start = end
      end = breaks.next()
    }
    // As a TextView sizes itself: whole pixels.
    val density = label.resources.displayMetrics.density
    return ceil(widest) / density
  }
}
