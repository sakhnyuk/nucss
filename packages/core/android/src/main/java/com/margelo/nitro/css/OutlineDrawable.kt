// `outline-*` on Android: the view's foreground, above its content and its children (CSS paints
// outlines last), the Android form of ios/Paint/BorderStyles.swift's `OutlinePainter` (a container
// layer high in the view's layer by its `zPosition`). It follows the view's transform and alpha as
// the view's own drawing does.
//
// The view's own foreground (a ripple, say) is wrapped and keeps being drawn under the outline.
// The outline is drawn outside the view's bounds by `outline-width` plus `outline-offset`; NitroUI's
// containers don't clip their children, so it shows. SHORTCUT (read, not measured): a parent that
// clips its children, and a view NitroUI clips to its outline (`overflow` with a corner radius:
// `clipToOutline`), cut it at the view's edge; the Swift lets the outline's ring through the view's
// mask instead.
//
// Changes from the Swift: the pieces are built for the box's size in pixels when the styles or the
// size change, lazily at the next draw; `auto` (the platform's focus ring) is a solid ring, as on
// iOS (Android draws no ring for a plain view either).

package com.margelo.nitro.css

import android.graphics.Canvas
import android.graphics.PixelFormat
import android.graphics.drawable.Drawable
import android.graphics.drawable.DrawableWrapper
import com.margelo.nitro.css.paint.BoxGeometry
import com.margelo.nitro.css.paint.CornerRadius
import com.margelo.nitro.css.paint.OutlinePieces

/** What the outline draws, its color resolved for the view's scheme; lengths in dp. */
internal class OutlineSpec(
  val density: Float,
  /** The box's corner radii (the outline's grow with it). */
  val radii: List<CornerRadius>,
  val continuous: Boolean,
  val width: Double,
  val offset: Double,
  /** A `CssLineStyle` code. */
  val style: Int,
  val color: Int,
)

internal class OutlineDrawable(platform: Drawable?) : DrawableWrapper(platform) {
  var spec: OutlineSpec? = null
    set(value) {
      field = value
      built = false
      invalidateSelf()
    }

  private var built = false
  private var builtWidth = -1
  private var builtHeight = -1
  private val pieces = ArrayList<PieceDraw>()

  /** Hooks the wrapped drawable to this one again (the view clears the callback of the foreground it replaces). */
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
    drawable?.draw(canvas)
    val s = spec ?: return
    val b = bounds
    build(s, b.width(), b.height())
    if (pieces.isEmpty()) return
    // A view draws its foreground in its content's coordinates: on a view that scrolls (a scroll view) the outline
    // would go with the content. It belongs to the box: drawn at the scroll offset, as a view draws its background.
    val host = callback as? android.view.View
    val save = canvas.save()
    canvas.translate(b.left.toFloat() + (host?.scrollX ?: 0), b.top.toFloat() + (host?.scrollY ?: 0))
    for (p in pieces) p.draw(canvas)
    canvas.restoreToCount(save)
  }

  private fun build(s: OutlineSpec, w: Int, h: Int) {
    if (built && w == builtWidth && h == builtHeight) return
    built = true
    builtWidth = w
    builtHeight = h
    pieces.clear()
    val d = s.density
    val g = BoxGeometry(w / d.toDouble(), h / d.toDouble(), radii = s.radii)
    for (piece in OutlinePieces.pieces(g, s.width, s.offset, s.style, s.color, s.continuous)) pieces.add(PieceDraw(piece, d))
  }
}
