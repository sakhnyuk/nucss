package com.margelo.nitro.css

import android.graphics.Matrix
import android.view.View
import android.view.ViewGroup

/**
 * The view a press at a screen point lands on, as CSS's hit-testing has it and Android's touch dispatch orders it: a
 * view is tested where its own box contains the point (its parent's first: a part outside the parent takes no press);
 * children top first — sorted by Z (stable, as `ViewGroup` dispatches), the last of equals first; a view not shown or
 * disabled takes none; `-nuc-hit` (CssPaint) leaves out a view that is no target itself (bit 1) or whose whole
 * subtree is none (bit 2). What `:active` follows (`StateObservers`).
 */
internal object HitTarget {
  private val location = IntArray(2)
  private val inverse = Matrix()
  private val point = FloatArray(2)

  fun at(root: View, rawX: Float, rawY: Float): View? {
    root.getLocationOnScreen(location)
    return find(root, rawX - location[0], rawY - location[1])
  }

  /** `x`, `y` in `view`'s own coordinates (its left and top at 0). */
  private fun find(view: View, x: Float, y: Float): View? {
    if (view.visibility != View.VISIBLE || !view.isEnabled) return null
    if (x < 0 || y < 0 || x >= view.width || y >= view.height) return null
    val hit = CssPaint.existing(view)?.hit ?: 0
    if (hit and 2 != 0) return null
    if (view is ViewGroup && view.childCount > 0) {
      val children = (0 until view.childCount).map { view.getChildAt(it) }.sortedBy { it.z }
      for (child in children.asReversed()) {
        // The point in the child's coordinates: past its position, scroll and transform.
        point[0] = x + view.scrollX - child.left
        point[1] = y + view.scrollY - child.top
        if (!child.matrix.isIdentity) {
          child.matrix.invert(inverse)
          inverse.mapPoints(point)
        }
        find(child, point[0], point[1])?.let { return it }
      }
    }
    return if (hit and 1 != 0) null else view
  }
}
