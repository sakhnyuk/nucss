package com.margelo.nitro.css

import android.graphics.Rect
import android.view.View
import android.view.ViewGroup
import java.util.WeakHashMap
import android.widget.TextView
import com.margelo.nitro.css.paint.CssObjectFit
import com.margelo.nitro.css.paint.CssTextAlign
import com.margelo.nitro.renderer.HybridImageViewSpec
import com.margelo.nitro.renderer.HybridLabelSpec
import com.margelo.nitro.renderer.ResizeMode
import com.margelo.nitro.renderer.TextAlignment
import com.margelo.nitro.renderer.ViewState

/**
 * What NitroUI paints again from its own props, set through those props, as `ios/PaintBridge.swift`
 * does: the value CSS chose is handed to the prop, as the app's JS would, only where CSS set it (the
 * engine never sends what the inline style sets).
 *
 * - The corner radius and the clipping: NitroUI rounds its own background, clips a container's
 *   children in `dispatchDraw` and sets the outline from `cornerRadius` and `clipsToBounds`.
 * - `text-align` through the label's `textAlign` prop (NitroUI keeps its gravity from it).
 * - `object-fit` through the image's `resizeMode` prop, then `afterUpdate` (it loads the picture
 *   again for the new mode there, as NitroUI's renderer does after a prop).
 *
 * The views' Nitro objects are reached through NitroUI's `ViewState` (the view's tag).
 */
internal object PaintBridge {
  fun sync(view: View, paint: ViewPaint) {
    val state = view.tag as? ViewState ?: return
    syncCorners(view, state, paint)
    syncTextAlign(view, state, paint)
    syncObjectFit(state, paint)
  }

  private fun syncCorners(view: View, state: ViewState, paint: ViewPaint) {
    val box = paint.box ?: return
    box.cornerRadius?.let { radius ->
      if (state.cornerRadius != radius.toDouble()) state.cornerRadius = radius.toDouble()
    }
    box.clipsContent?.let { clips ->
      if (state.clipsToBounds != clips) state.clipsToBounds = clips
      clipOwnDrawing(view, clips)
    }
    box.synced()
  }

  /**
   * NitroUI's `clipsToBounds` on Android clips a container's children and a rounded view's outline,
   * but not a plain view's own drawing (its containers set `clipChildren = false`): an image with
   * `object-fit: cover` overflowed its box. On iOS the prop clips any view. A view that isn't a
   * container and that CSS clips gets clip bounds of its own size, following its layout.
   */
  private fun clipOwnDrawing(view: View, clips: Boolean) {
    if (view is ViewGroup) return
    val listening = clipped.containsKey(view)
    if (clips) {
      view.clipBounds = Rect(0, 0, view.width, view.height)
      if (!listening) {
        clipped[view] = Unit
        view.addOnLayoutChangeListener(clipFollower)
      }
    } else if (listening) {
      clipped.remove(view)
      view.removeOnLayoutChangeListener(clipFollower)
      view.clipBounds = null
    }
  }

  private val clipped = WeakHashMap<View, Unit>()

  /** Keeps a clipped view's clip bounds at its size. */
  private val clipFollower =
    View.OnLayoutChangeListener { v, left, top, right, bottom, _, _, _, _ ->
      val want = Rect(0, 0, right - left, bottom - top)
      if (v.clipBounds != want) v.clipBounds = want
    }

  private fun syncTextAlign(view: View, state: ViewState, paint: ViewPaint) {
    val label = view as? TextView ?: return
    val text = paint.text ?: return
    if (!text.alignTouched) return
    val spec = state.owner as? HybridLabelSpec ?: return
    val rtl = label.layoutDirection == View.LAYOUT_DIRECTION_RTL
    val want =
      when (text.align?.let { a -> CssTextAlign.entries.firstOrNull { it.code == a } }) {
        CssTextAlign.START -> TextAlignment.START
        CssTextAlign.END -> TextAlignment.END
        CssTextAlign.LEFT -> if (rtl) TextAlignment.END else TextAlignment.START
        CssTextAlign.RIGHT -> if (rtl) TextAlignment.START else TextAlignment.END
        CssTextAlign.CENTER -> TextAlignment.CENTER
        CssTextAlign.JUSTIFY -> TextAlignment.JUSTIFY
        null -> null
      }
    if (spec.textAlign != want) spec.textAlign = want
  }

  /** SHORTCUT, as on iOS: `scale-down` is `contain` (NitroUI's loader doesn't give the picture's natural size). */
  private fun syncObjectFit(state: ViewState, paint: ViewPaint) {
    if (!paint.objectFitTouched) return
    val spec = state.owner as? HybridImageViewSpec ?: return
    val want =
      when (paint.objectFit?.let { f -> CssObjectFit.entries.firstOrNull { it.code == f } }) {
        CssObjectFit.FILL -> ResizeMode.STRETCH
        CssObjectFit.CONTAIN -> ResizeMode.CONTAIN
        CssObjectFit.COVER -> ResizeMode.COVER
        CssObjectFit.UNSCALED -> ResizeMode.CENTER
        CssObjectFit.SCALE_DOWN -> ResizeMode.CONTAIN
        null -> null
      }
    if (spec.resizeMode != want) {
      spec.resizeMode = want
      spec.afterUpdate()
    }
  }
}
