package com.margelo.nitro.css

import android.graphics.BlendMode
import android.graphics.BlendModeColorFilter
import android.graphics.RenderEffect
import android.graphics.Shader
import android.os.Build
import android.view.View
import com.margelo.nitro.css.paint.CssFilterOp
import com.margelo.nitro.css.paint.Filter
import com.margelo.nitro.css.paint.StyleValue
import com.margelo.nitro.css.paint.drawnDropShadow
import com.margelo.nitro.css.view.CssViewGroup

/**
 * `filter` on Android, the part `ios/Paint/Effects.swift` draws: `opacity()` multiplies the view's
 * alpha, and one `drop-shadow()` is a render effect of the view (API 31): the view's drawing tinted
 * with the shadow's color, blurred, moved by the offset and drawn under the view's drawing.
 *
 * The effect is the chain NitroUI's own image drop shadow uses (its `DropShadowRenderer`). Seen on
 * API 36: the shadow shows outside the view's bounds, under what is beside the view. Not tried on
 * API 31–35. SHORTCUT: only the last `drop-shadow()` of a list is drawn (as on iOS, whose layer has
 * one shadow). The other functions aren't drawn on either platform; each is reported once.
 */
internal object Effects {
  /** The product of the `opacity()` functions of a `filter` value; 1 for none. */
  fun filterOpacity(value: StyleValue, view: View): Float {
    val filters = (value as? StyleValue.Filters)?.filters ?: return 1f
    var opacity = 1f
    for (f in filters) {
      when {
        f is Filter.Amount && f.op == CssFilterOp.OPACITY -> opacity *= f.value.coerceIn(0f, 1f)
        f is Filter.DropShadow ->
          if (Build.VERSION.SDK_INT < 31) CssPaint.report("filter: drop-shadow() needs Android 12 (API 31) or later")
        f is Filter.Amount -> CssPaint.report("filter: ${f.op.name.lowercase()}() isn't drawn yet")
        else -> CssPaint.report("filter: this function isn't drawn yet")
      }
    }
    return opacity
  }

  /** The `drop-shadow()` of a `filter` value that is drawn: the last ([drawnDropShadow]). */
  fun dropShadow(value: StyleValue): Filter.DropShadow? {
    val shadows = (value as? StyleValue.Filters)?.filters?.count { it is Filter.DropShadow } ?: return null
    if (shadows > 1) CssPaint.report("filter: only the last drop-shadow() is drawn")
    return drawnDropShadow(value)
  }

  /** What [applyShadow] last set on a view, so a frame that changes nothing sets nothing. */
  class ShadowState {
    var x = 0f
    var y = 0f
    var blur = 0f
    var color = 0
    var set = false
  }

  /**
   * Draws `shadow` (lengths in dp, `color` resolved) under the view's drawing, or no shadow for
   * `null`. A shadow that would draw nothing (transparent) is no effect at all: a render effect
   * costs the view a layer.
   *
   * On a `CssViewGroup` with `alpha == 1` and `!clipToOutline`, routes through [DropShadowDrawer]
   * (cached ALPHA_8 analytical silhouette once stable, or a `1/k`-scaled `RenderNode` on API 31+ for dynamic
   * subtrees / warm-up); falls back to `view.setRenderEffect(...)` on API 31+ for leaf views and alpha/outline-clipped views.
   */
  fun applyShadow(view: View, state: ShadowState, shadow: Filter.DropShadow?, color: Int, box: BoxStyle? = null) {
    val visible = shadow != null && (color ushr 24) != 0
    if (view is CssViewGroup) {
      if (!visible) {
        view.dropShadowDrawer?.configure(0f, 0f, 0f, 0, false)
        if (state.set && Build.VERSION.SDK_INT >= 31) {
          view.setRenderEffect(null)
          state.set = false
        }
        return
      }
      if (DropShadowDrawer.supports(view, box)) {
        if (state.set && Build.VERSION.SDK_INT >= 31) {
          view.setRenderEffect(null)
          state.set = false
        }
        shadow!!
        val drawer = view.dropShadowDrawer ?: DropShadowDrawer(view).also { view.dropShadowDrawer = it }
        drawer.configure(shadow.x, shadow.y, shadow.blur, color, true)
        return
      }
      view.dropShadowDrawer?.configure(0f, 0f, 0f, 0, false)
    }
    if (Build.VERSION.SDK_INT < 31) return
    if (!visible) {
      if (state.set) {
        view.setRenderEffect(null)
        state.set = false
      }
      return
    }
    shadow!!
    if (state.set && state.x == shadow.x && state.y == shadow.y && state.blur == shadow.blur && state.color == color) return
    val d = view.resources.displayMetrics.density
    val content = RenderEffect.createOffsetEffect(0f, 0f)
    var halo = RenderEffect.createColorFilterEffect(BlendModeColorFilter(color, BlendMode.SRC_IN), content)
    // CSS's blur radius is twice the deviation; Android's radius for a deviation σ is (σ − 0.5) / 0.57735.
    val sigma = maxOf(shadow.blur, 0f) * d / 2
    val radius = ((sigma - 0.5f) / 0.57735f).coerceAtLeast(0f)
    if (radius > 0f) halo = RenderEffect.createBlurEffect(radius, radius, halo, Shader.TileMode.DECAL)
    if (shadow.x != 0f || shadow.y != 0f) halo = RenderEffect.createOffsetEffect(shadow.x * d, shadow.y * d, halo)
    view.setRenderEffect(RenderEffect.createBlendModeEffect(halo, content, BlendMode.SRC_OVER))
    state.x = shadow.x
    state.y = shadow.y
    state.blur = shadow.blur
    state.color = color
    state.set = true
  }
}
