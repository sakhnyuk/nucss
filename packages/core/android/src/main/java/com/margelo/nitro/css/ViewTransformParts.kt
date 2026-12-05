package com.margelo.nitro.css

import android.graphics.Matrix
import android.view.View
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.sin

/**
 * A 2D transform as a view's own properties: `T(translation) · R(rotation) · S(scale)` about the view's top left, the
 * order Android composes them in (`View.getMatrix`), so the touch dispatch maps a press through it. A matrix with a
 * skew or a perspective has no such form ([of] gives `null`).
 */
internal class ViewTransformParts(
  val translationX: Float,
  val translationY: Float,
  /** Degrees, clockwise on screen as CSS's `rotate()`. */
  val rotation: Float,
  val scaleX: Float,
  val scaleY: Float,
) {
  fun applyTo(view: View) {
    view.pivotX = 0f
    view.pivotY = 0f
    if (view.translationX != translationX) view.translationX = translationX
    if (view.translationY != translationY) view.translationY = translationY
    if (view.rotation != rotation) view.rotation = rotation
    if (view.scaleX != scaleX) view.scaleX = scaleX
    if (view.scaleY != scaleY) view.scaleY = scaleY
  }

  companion object {
    val IDENTITY = ViewTransformParts(0f, 0f, 0f, 1f, 1f)
    private const val EPSILON = 1e-5

    /** The parts of a matrix in pixels from the view's top left, or `null` when it skews or has a perspective. */
    fun of(matrix: Matrix): ViewTransformParts? {
      val v = FloatArray(9).also(matrix::getValues)
      val w = v[Matrix.MPERSP_2].toDouble()
      if (abs(v[Matrix.MPERSP_0]) > EPSILON || abs(v[Matrix.MPERSP_1]) > EPSILON || abs(w) < EPSILON) return null
      val a = v[Matrix.MSCALE_X] / w
      val c = v[Matrix.MSKEW_X] / w
      val b = v[Matrix.MSKEW_Y] / w
      val d = v[Matrix.MSCALE_Y] / w
      val tx = (v[Matrix.MTRANS_X] / w).toFloat()
      val ty = (v[Matrix.MTRANS_Y] / w).toFloat()
      // [[a c], [b d]] = R(θ) · [[sx k], [0 sy]]: no skew when k is 0.
      val sx = hypot(a, b)
      if (sx < EPSILON) {
        // The x axis collapsed (scaleX(0)): no rotation to read; the y axis must stay on its own.
        if (abs(c) > EPSILON) return null
        return ViewTransformParts(tx, ty, 0f, 0f, d.toFloat())
      }
      val theta = atan2(b, a)
      val cs = cos(theta)
      val sn = sin(theta)
      val k = cs * c + sn * d
      val sy = -sn * c + cs * d
      if (abs(k) > EPSILON * maxOf(1.0, abs(sx), abs(sy))) return null
      return ViewTransformParts(tx, ty, Math.toDegrees(theta).toFloat(), sx.toFloat(), sy.toFloat())
    }
  }
}
