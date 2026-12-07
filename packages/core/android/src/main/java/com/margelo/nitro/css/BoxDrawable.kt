// The box of a view as one `Drawable`, the view's background: the Android form of what
// ios/Paint/BoxStyle.swift's `BoxPainter`, Shadows.swift's `ShadowPainter` and Backgrounds.swift's
// `LayersPainter` put in the view's layer as sublayers. Bottom to top (docs/internals/ANDROID.md "The painter"):
// the outer shadows, the view's own background drawable (NitroUI's, which it keeps mutating from its
// props), the CSS background color and the background layers, the border, the inset shadows. The
// outline is the view's foreground (OutlineDrawable.kt), above the children.
//
// The view's own background is wrapped (`DrawableWrapper`): it keeps being drawn, its invalidations
// reach the view through this drawable, it keeps the view's bounds, state, visibility and outline
// (NitroUI's corner radius and `clipToOutline` read the outline). Where NitroUI doesn't round it —
// radii that differ, elliptical ones, `corner-shape: squircle` — it is clipped to the box's outer
// edge here.
//
// Changes from the Swift:
// - Everything is drawn by this one drawable, also a box one `CALayer` could draw (the Swift keeps
//   that on the view's own layer); a uniform circular radius is also handed to NitroUI's
//   `cornerRadius` prop (BoxStyle.kt), which rounds its own background and clips the children.
// - Paths and paints are built for the box's size in pixels when the styles or the size change
//   (`build`), lazily at the next draw; drawing allocates nothing.
// - An outer shadow is drawn outside the view's bounds: View records its background in a
//   `RenderNode` that doesn't clip to the drawable's bounds, and NitroUI's containers don't clip
//   their children (`clipChildren = false`). SHORTCUT (read in the platform's and NitroUI's code,
//   not measured): a parent that clips its children (not a NitroUI container), a view whose alpha is
//   below 1 (the platform's alpha layer is the view's bounds; NitroUI's own shadows avoid it in its
//   container's `onSetAlpha`, which this package can't reach) and a view NitroUI clips to its
//   outline (`overflow` with a radius) cut the outer shadows at the view's edge.
// - `background-clip: content-box` is the padding box, as on iOS (the used padding isn't known).
// - Image layers: a drawable of the stylesheet's image (CssImages.kt) per tile; nothing until it is loaded, then
//   the box is drawn again. Dropped, as in the Swift: `background-clip: text` (reported).

package com.margelo.nitro.css

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.RectF
import android.graphics.drawable.Drawable
import android.graphics.drawable.DrawableWrapper
import android.os.Build
import com.margelo.nitro.css.paint.BorderPieces
import com.margelo.nitro.css.paint.BoxGeometry
import com.margelo.nitro.css.paint.BoxPaths
import com.margelo.nitro.css.paint.CornerRadius
import com.margelo.nitro.css.paint.GradientPlan
import com.margelo.nitro.css.paint.GradientRamp
import com.margelo.nitro.css.paint.CssLayerClip
import com.margelo.nitro.css.paint.CssLayerRepeat
import com.margelo.nitro.css.paint.Layer
import com.margelo.nitro.css.paint.LayerBoxes
import com.margelo.nitro.css.paint.LayerImage
import com.margelo.nitro.css.paint.Shadow
import com.margelo.nitro.css.paint.ShadowPaths
import com.margelo.nitro.css.paint.TileRun
import kotlin.math.max

/** What the box draws, its colors resolved for the view's scheme; lengths in dp. */
internal class BoxSpec(
  val density: Float,
  /** Border widths: top, right, bottom, left. */
  val widths: List<Double>,
  /** Corner radii: top-left, top-right, bottom-right, bottom-left. */
  val radii: List<CornerRadius>,
  /** `corner-shape: squircle`. */
  val continuous: Boolean,
  /** The view's own background is clipped to the box's corners (NitroUI doesn't round it to them). */
  val clipPlatform: Boolean,
  /** `background-color`; `null`: none. */
  val background: Int?,
  /** `border-*-style` codes and resolved `border-*-color`s, per side. */
  val borderStyles: IntArray,
  val borderColors: IntArray,
  /** `box-shadow`, the first on top, and each one's color. */
  val shadows: List<Shadow>,
  val shadowColors: IntArray,
  /** `background-image`, the first on top, and each gradient's stops resolved. */
  val layers: List<Layer>,
  val layerStops: List<List<GradientRamp.Stop>>,
)

internal class BoxDrawable(platform: Drawable?) : DrawableWrapper(platform) {
  /** What to draw; a new one is built at the next draw. */
  var spec: BoxSpec? = null
    set(value) {
      field = value
      built = false
      invalidateSelf()
    }

  private var built = false
  private var builtWidth = -1
  private var builtHeight = -1
  private var hasBox = false
  private var hasRadii = false
  private var hasInner = false
  private val outerPath = Path()
  private val innerPath = Path()
  private val innerBounds = RectF()
  private val backgroundPaint = Paint(Paint.ANTI_ALIAS_FLAG)
  /** In drawing order (the last shadow first). */
  private val outerShadows = ArrayList<ShadowDraw>()
  private val innerShadows = ArrayList<ShadowDraw>()
  /** In drawing order (the bottom layer first). */
  private val layers = ArrayList<LayerDraw>()
  private var blends = false
  private val pieces = ArrayList<PieceDraw>()

  /**
   * Hooks the wrapped drawable to this one again: the view clears the callback of the background it
   * replaces (the drawable wrapped here) when this one is set.
   */
  fun adopt() {
    val inner = drawable ?: return
    inner.callback = this
    inner.setVisible(isVisible, false)
    inner.state = state
    inner.bounds = bounds
  }

  /** `visibility: hidden`: draws nothing, the wrapped drawable neither (Visibility.kt). */
  var concealed = false
    set(value) {
      if (field == value) return
      field = value
      invalidateSelf()
    }

  override fun getOpacity(): Int = PixelFormat.TRANSLUCENT

  override fun getConstantState(): ConstantState? = null

  override fun draw(canvas: Canvas) {
    if (concealed) return
    val s = spec
    val inner = drawable
    if (s == null) {
      inner?.draw(canvas)
      return
    }
    val b = bounds
    build(s, b.width(), b.height())
    val left = b.left.toFloat()
    val top = b.top.toFloat()
    val save = canvas.save()
    canvas.translate(left, top)
    // Outer shadows: outside the border edge only.
    if (hasBox && outerShadows.isNotEmpty()) {
      val clip = canvas.save()
      canvas.clipOutPath(outerPath)
      for (shadow in outerShadows) shadow.draw(canvas)
      canvas.restoreToCount(clip)
    }
    // The view's own background, in its own bounds.
    if (inner != null) {
      val clip = canvas.save()
      if (s.clipPlatform && hasBox && hasRadii) canvas.clipPath(outerPath)
      canvas.translate(-left, -top)
      inner.draw(canvas)
      canvas.restoreToCount(clip)
    }
    // The background color and layers, isolated while a layer blends with the ones under it.
    val isolated = if (blends && Build.VERSION.SDK_INT >= 29) canvas.saveLayer(0f, 0f, b.width().toFloat(), b.height().toFloat(), null) else -1
    if (s.background != null && hasBox) {
      if (hasRadii) canvas.drawPath(outerPath, backgroundPaint) else canvas.drawRect(0f, 0f, b.width().toFloat(), b.height().toFloat(), backgroundPaint)
    }
    for (layer in layers) layer.draw(canvas)
    if (isolated >= 0) canvas.restoreToCount(isolated)
    for (piece in pieces) piece.draw(canvas)
    // Inset shadows: inside the padding edge.
    if (hasInner && innerShadows.isNotEmpty()) {
      val clip = canvas.save()
      canvas.clipPath(innerPath)
      for (shadow in innerShadows) shadow.draw(canvas)
      canvas.restoreToCount(clip)
    }
    canvas.restoreToCount(save)
  }

  /** The paths and paints for a box `w` × `h` pixels, once per spec and size. */
  private fun build(s: BoxSpec, w: Int, h: Int) {
    if (built && w == builtWidth && h == builtHeight) return
    built = true
    builtWidth = w
    builtHeight = h
    val d = s.density
    val g = BoxGeometry(w / d.toDouble(), h / d.toDouble(), s.widths, s.radii)
    val c = s.continuous
    hasBox = w > 0 && h > 0
    hasRadii = g.radii.any { !it.isZero }
    AndroidPathSink.fill(outerPath, BoxPaths.outerShape(g, c), d)
    val inner = BoxPaths.innerShape(g, c)
    AndroidPathSink.fill(innerPath, inner, d)
    hasInner = !inner.isEmpty
    innerPath.computeBounds(innerBounds, true)
    s.background?.let { backgroundPaint.color = it }

    outerShadows.clear()
    innerShadows.clear()
    for (i in s.shadows.indices.reversed()) {
      val shadow = s.shadows[i]
      val path = AndroidPathSink.path(ShadowPaths.path(g, shadow, c), d)
      if (path.isEmpty) continue
      // CSS's blur radius is twice the deviation.
      val sigma = max(shadow.blur, 0f) * d / 2
      val draw = ShadowDraw(
        path,
        s.shadowColors[i],
        sigma,
        if (shadow.inset) innerBounds else null,
        if (shadow.inset) null else ShadowPaths.shape(g, shadow, c, d.toDouble()),
      )
      if (shadow.inset) innerShadows.add(draw) else outerShadows.add(draw)
    }

    layers.clear()
    val boxes = LayerBoxes(g, List(4) { 0.0 }, c)
    layers.addAll(LayerDraw.build(s.layers, s.layerStops, boxes, d, callback as? android.view.View, mask = false))
    blends = layers.any { it.blends }

    pieces.clear()
    for (piece in BorderPieces.border(g, s.borderStyles, s.borderColors, c)) pieces.add(PieceDraw(piece, d))
  }
}
