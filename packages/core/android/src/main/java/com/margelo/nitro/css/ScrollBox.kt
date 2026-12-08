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
import android.view.ViewGroup
import android.widget.HorizontalScrollView
import android.widget.ScrollView
import java.lang.ref.WeakReference
import java.util.WeakHashMap
import kotlin.math.roundToInt

internal object ScrollBox {
  private val rtlStates = WeakHashMap<View, RtlScrollState>()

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

  /**
   * Sets whether a scroll view's CSS `direction` is RTL: starts scrolled to its right edge once content overflows,
   * and resets to the left edge if toggled back to LTR. Zero overhead on LTR scroll views.
   */
  fun syncDirection(view: View, rtl: Boolean) {
    val scroller = horizontalScroller(view) ?: return
    if (rtl) {
      val state = rtlStates.getOrPut(view) { RtlScrollState(scroller) }
      state.tryInitialize()
    } else {
      val state = rtlStates.remove(view) ?: return
      val wasInitialized = state.initialized
      state.detach()
      if (wasInitialized && scroller.scrollX > 0) scroller.scrollTo(0, scroller.scrollY)
    }
  }

  /** Re-checks RTL initial scroll offset after a layout resize. */
  fun resized(view: View) {
    rtlStates[view]?.tryInitialize()
  }

  private fun horizontalScroller(view: View): HorizontalScrollView? =
    when (view) {
      is HorizontalScrollView -> view
      is ViewGroup -> (0 until view.childCount).firstNotNullOfOrNull { view.getChildAt(it) as? HorizontalScrollView }
      else -> null
    }

  private class RtlScrollState(scroller: HorizontalScrollView) {
    private val scrollerRef = WeakReference(scroller)
    private var contentRef: WeakReference<View>? = null
    private var lastMaxScrollX: Int? = null
    private var detached = false
    var initialized = false
      private set

    private val layoutListener =
      View.OnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> tryInitialize() }

    init {
      scroller.addOnLayoutChangeListener(layoutListener)
      scroller.post { tryInitialize() }
    }

    fun tryInitialize() {
      if (detached) return
      val scroller = scrollerRef.get() ?: return
      val content = scroller.getChildAt(0) ?: return
      if (contentRef?.get() !== content) {
        contentRef?.get()?.removeOnLayoutChangeListener(layoutListener)
        contentRef = WeakReference(content)
        content.addOnLayoutChangeListener(layoutListener)
      }
      val viewport = scroller.width - scroller.paddingLeft - scroller.paddingRight
      if (viewport <= 0) return
      val maxScrollX = (content.width - viewport).coerceAtLeast(0)
      if (maxScrollX <= 0) {
        if (initialized) lastMaxScrollX = 0
        return
      }
      if (!initialized) {
        initialized = true
        lastMaxScrollX = maxScrollX
        if (scroller.scrollX != maxScrollX) scroller.scrollTo(maxScrollX, scroller.scrollY)
      } else {
        val prev = lastMaxScrollX
        lastMaxScrollX = maxScrollX
        // Keep pinned to the right (start) edge when content grows while the user hasn't scrolled away.
        if (prev != null && kotlin.math.abs(scroller.scrollX - prev) <= 2 && maxScrollX != prev) {
          scroller.scrollTo(maxScrollX, scroller.scrollY)
        }
      }
    }

    fun detach() {
      detached = true
      scrollerRef.get()?.removeOnLayoutChangeListener(layoutListener)
      scrollerRef.clear()
      contentRef?.get()?.removeOnLayoutChangeListener(layoutListener)
      contentRef = null
    }
  }
}
