package com.nucss.paint
import android.graphics.Matrix
import android.view.View

/**
 * A 2D transform as a view's own properties: `T(translation) · R(rotation) · S(scale)` about the view's top left, the
 * order Android composes them in (`View.getMatrix`), so the touch dispatch maps a press through it. A matrix with a
 * skew or a perspective has no such form ([of] gives `null`).
 */
class ViewTransformParts(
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

    /** Applies `[translationX, translationY, rotationDeg, scaleX, scaleY]` directly with zero allocations. */
    fun applyPartsTo(view: View, parts: FloatArray) {
      view.pivotX = 0f
      view.pivotY = 0f
      val tx = parts[0]
      val ty = parts[1]
      val rot = parts[2]
      val sx = parts[3]
      val sy = parts[4]
      if (view.translationX != tx) view.translationX = tx
      if (view.translationY != ty) view.translationY = ty
      if (view.rotation != rot) view.rotation = rot
      if (view.scaleX != sx) view.scaleX = sx
      if (view.scaleY != sy) view.scaleY = sy
    }

    /**
     * The parts of a matrix in pixels from the view's top left, or `null` when it skews or has a perspective.
     *
     * UI-thread-only and non-reentrant (reuses [Transforms.uiScratch]).
     */
    fun of(matrix: Matrix): ViewTransformParts? {
      val scratch = Transforms.uiScratch
      matrix.getValues(scratch.mat9)
      if (!TransformMath.decompose2D(scratch.mat9, scratch.parts)) return null
      val p = scratch.parts
      return ViewTransformParts(p[0], p[1], p[2], p[3], p[4])
    }
  }
}
