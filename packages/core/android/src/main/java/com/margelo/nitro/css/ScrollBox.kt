// A scroll view painted by CSS. The scroll view is NitroUI's (`android.widget.ScrollView`) and scrolling is its own;
// this file is what the painter tells it about its CSS box: its border.
//
// To a `ViewGroup` a border is its padding: the child is laid out at the padding's corner, a scroll view's range
// leaves the padding out, and with `clipToPadding` the children are clipped inside it. Without it the platform's
// layout pass puts the content at the scroll view's corner (over the border; the engine's frame for it starts at the
// padding box), the range is short by the border, and the content draws over the border while it scrolls. Set when a
// border width changes; nothing per scroll frame. The Android form of `ios/Paint/ScrollBox.swift`'s border (iOS needs
// more: there the painter's own layers move with the content; here the view's background doesn't, and the drawables
// of the foreground draw at the scroll offset themselves, `OutlineDrawable` / `MaskDrawable`).

package com.margelo.nitro.css

import android.view.View
import android.widget.HorizontalScrollView
import android.widget.ScrollView
import kotlin.math.roundToInt

internal object ScrollBox {
  /** The used border widths in dp (top, right, bottom, left) of a view that may be a scroll view. */
  fun sync(view: View, widths: List<Double>) {
    if (view !is ScrollView && view !is HorizontalScrollView) return
    val density = view.resources.displayMetrics.density
    val px = widths.map { (it * density).roundToInt().coerceAtLeast(0) }
    val (top, right, bottom, left) = px
    if (view.paddingLeft != left || view.paddingTop != top || view.paddingRight != right || view.paddingBottom != bottom) {
      view.setPadding(left, top, right, bottom)
    }
    // NitroUI's scroll view leaves `clipToPadding` off (it clips at its own edge): on only while there is a border.
    val clips = px.any { it > 0 }
    if (view.clipToPadding != clips) view.clipToPadding = clips
  }
}
