// `mask-image` on Android: the view's foreground, drawn after its content and its children (and over the outline,
// which the mask covers too), composites the mask's layers into the view with `DST_IN`: what the mask doesn't cover
// is cleared. That only touches the view's own pixels when the view draws into a layer of its own, so a masked view
// gets a hardware layer (BoxStyle.kt). It works on any view: our `View`, NitroUI's label and image.
//
// The layers are the background's (`LayerDraw`: gradients and images, tiles, clips), composed by `mask-composite`,
// a luminance mask's stops and images as alpha. The view's own foreground (a ripple, the outline) is wrapped.

package com.margelo.nitro.css

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.PixelFormat
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.drawable.Drawable
import android.graphics.drawable.DrawableWrapper
import com.margelo.nitro.css.paint.BoxGeometry
import com.margelo.nitro.css.paint.CornerRadius
import com.margelo.nitro.css.paint.GradientRamp
import com.margelo.nitro.css.paint.Layer
import com.margelo.nitro.css.paint.LayerBoxes

/** What the mask draws; lengths in dp. */
internal class MaskSpec(
  val density: Float,
  val widths: List<Double>,
  val radii: List<CornerRadius>,
  val continuous: Boolean,
  /** `mask-image`, the first on top, and each gradient's stops resolved. */
  val layers: List<Layer>,
  val layerStops: List<List<GradientRamp.Stop>>,
)

internal class MaskDrawable(platform: Drawable?) : DrawableWrapper(platform) {
  var spec: MaskSpec? = null
    set(value) {
      field = value
      built = false
      invalidateSelf()
    }

  private var built = false
  private var builtWidth = -1
  private var builtHeight = -1
  private val layers = ArrayList<LayerDraw>()
  private val composite = Paint().also { it.xfermode = PorterDuffXfermode(PorterDuff.Mode.DST_IN) }

  /** Hooks the wrapped drawable to this one again (the view clears the callback of the foreground it replaces). */
  fun adopt() {
    val inner = drawable ?: return
    inner.callback = this
    inner.setVisible(isVisible, false)
    inner.state = state
    inner.bounds = bounds
  }

  override fun getOpacity(): Int = PixelFormat.TRANSLUCENT

  override fun getConstantState(): ConstantState? = null

  override fun draw(canvas: Canvas) {
    drawable?.draw(canvas)
    val s = spec ?: return
    val b = bounds
    if (b.width() <= 0 || b.height() <= 0) return
    if (!built || builtWidth != b.width() || builtHeight != b.height()) {
      built = true
      builtWidth = b.width()
      builtHeight = b.height()
      val d = s.density
      val g = BoxGeometry(b.width() / d.toDouble(), b.height() / d.toDouble(), s.widths, s.radii)
      layers.clear()
      // A mask's boxes start at the border box (CSS Masking 1): the engine's tiles say so.
      layers.addAll(LayerDraw.build(s.layers, s.layerStops, LayerBoxes(g, List(4) { 0.0 }, s.continuous), d, callback as? android.view.View, mask = true))
    }
    // A view draws its foreground in its content's coordinates: on a view that scrolls (a scroll view) the mask is the
    // box's, at the scroll offset, as a view draws its background.
    val host = callback as? android.view.View
    val (x, y) = (b.left + (host?.scrollX ?: 0)).toFloat() to (b.top + (host?.scrollY ?: 0)).toFloat()
    // The mask in a layer of its own, then kept where it covers: everything else of the view is cleared.
    val save = canvas.saveLayer(x, y, x + b.width(), y + b.height(), composite)
    canvas.translate(x, y)
    for (layer in layers) layer.draw(canvas)
    canvas.restoreToCount(save)
  }
}
