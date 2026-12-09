package com.margelo.nitro.css

import androidx.annotation.Keep
import com.facebook.proguard.annotations.DoNotStrip
import com.margelo.nitro.css.paint.ColorSpaceCode
import com.margelo.nitro.css.paint.Frame
import com.margelo.nitro.css.paint.GradientStop
import com.margelo.nitro.css.paint.Layer
import com.margelo.nitro.css.paint.LayerImage
import com.margelo.nitro.css.paint.SID
import com.margelo.nitro.css.paint.Shadow
import com.margelo.nitro.css.paint.StyleValue
import com.margelo.nitro.css.view.CssViewGroup
import com.margelo.nitro.renderer.AndroidHost
import com.margelo.nitro.renderer.NativeView
import com.margelo.nitro.renderer.ViewOperations
import com.margelo.nitro.renderer.ViewState

/**
 * The native side of `CssView` (src/CssView.nitro.ts), nucss's `View`. Built as NitroUI's own views are (its
 * glass views): NitroUI's `ViewState` does what its container view does — props, frames, children, gestures,
 * animations, background color, border, corners, clipping — over our [CssViewGroup], and nucss's painter
 * already draws over `ViewState`'s background. The two things only NitroUI's container class draws, the `style`
 * prop's linear gradient and box shadows, are drawn by the painter as the view's inline style
 * ([CssPaint.setInline]): where the view's CSS sets the same property, the inline value wins.
 */
@DoNotStrip
@Keep
class HybridCssView
private constructor(
  override val nativeState: ViewState,
) : HybridCssViewSpec(), NativeView, ViewOperations by nativeState {
  private var gradient: CssLinearGradient? = null

  init {
    nativeState.bind(this)
    NucNative.install()
    // The painter finds the view by its node from the start, in whatever window it is shown.
    NodeViews.add(this)
    val node = NodeViews.nodeOf(this)
    val states = NucNative.initElement(node, 1)
    if ((states and (1 or 16)) != 0) {
      StateObservers.track(nativeState.view, node)
    }
  }

  /** NitroUI's rule: a color replaces the gradient. */
  override fun setBackgroundColor(color: Double?) {
    nativeState.setBackgroundColor(color)
    if (gradient != null) {
      gradient = null
      (nativeState.view as CssViewGroup).resized = null
      CssPaint.setInline(nativeState.view, listOf(SID.BACKGROUND_IMAGE to null))
    }
  }

  override fun setBackgroundGradient(gradient: CssLinearGradient) {
    require(gradient.colors.size >= 2) { "Linear gradients require at least two colors." }
    gradient.colors.forEach { rgba(it) }
    gradient.locations?.let { locations ->
      require(locations.size == gradient.colors.size) { "Gradient locations must match the number of colors." }
      var previous = 0.0
      for (l in locations) {
        require(l.isFinite() && l >= previous && l <= 1) { "Gradient locations must be ascending values between zero and one." }
        previous = l
      }
    }
    listOfNotNull(gradient.start, gradient.end).forEach {
      require(it.x.isFinite() && it.y.isFinite()) { "Gradient start and end coordinates must be finite." }
    }
    // NitroUI's rule: the gradient replaces the background color.
    nativeState.setBackgroundColor(null)
    this.gradient = gradient
    (nativeState.view as CssViewGroup).resized = {
      if (this.gradient != null) CssPaint.setInline(nativeState.view, listOf(SID.BACKGROUND_IMAGE to gradientValue()))
    }
    CssPaint.setInline(nativeState.view, listOf(SID.BACKGROUND_IMAGE to gradientValue()))
  }

  /**
   * The gradient as a CSS background layer over the border box: NitroUI's points are fractions of the view's size,
   * the stops evenly spaced unless given, colors interpolated in sRGB.
   */
  private fun gradientValue(): StyleValue? {
    val g = gradient ?: return null
    val density = nativeState.view.resources.displayMetrics.density
    val w = nativeState.view.width / density
    val h = nativeState.view.height / density
    val sx = g.start?.x ?: 0.5
    val sy = g.start?.y ?: 0.0
    val ex = g.end?.x ?: 0.5
    val ey = g.end?.y ?: 1.0
    val count = g.colors.size
    val stops = g.colors.mapIndexed { i, color ->
      GradientStop((g.locations?.get(i) ?: (i.toDouble() / (count - 1))).toFloat(), rgba(color))
    }
    val layer = Layer(
      image = LayerImage.Linear((sx * w).toFloat(), (sy * h).toFloat(), (ex * w).toFloat(), (ey * h).toFloat()),
      tile = Frame(0f, 0f, w, h),
      space = ColorSpaceCode.SRGB.code,
      stops = stops,
    )
    return StyleValue.Layers(listOf(layer))
  }

  override fun setBoxShadows(shadows: Array<CssBoxShadow>) {
    val list = shadows.map {
      require(it.offsetX.isFinite() && it.offsetY.isFinite() && it.blurRadius.isFinite() && it.blurRadius >= 0 &&
        it.spreadDistance.isFinite()) { "Box shadow offsets, blur and spread must be finite, and blur not negative." }
      Shadow(it.offsetX.toFloat(), it.offsetY.toFloat(), it.blurRadius.toFloat(), it.spreadDistance.toFloat(), it.inset, rgba(it.color))
    }
    CssPaint.setInline(nativeState.view, listOf(SID.BOX_SHADOW to if (list.isEmpty()) null else StyleValue.Shadows(list)))
  }

  companion object : HybridCssViewSpec.Companion {
    override fun constructor(): HybridCssView = HybridCssView(ViewState(CssViewGroup(AndroidHost.context)))

    /** A NitroUI color, `0xRRGGBBAA`, as the painter's sRGB value. */
    private fun rgba(color: Double): StyleValue {
      require(color >= 0 && color <= 0xffffffffL.toDouble() && color == Math.floor(color)) {
        "Invalid color $color: expected an integer between 0 and 0xffffffff in 0xRRGGBBAA format."
      }
      val v = color.toLong()
      return StyleValue.Rgba(((v shr 24) and 0xff).toInt(), ((v shr 16) and 0xff).toInt(), ((v shr 8) and 0xff).toInt(), (v and 0xff).toInt())
    }
  }
}
