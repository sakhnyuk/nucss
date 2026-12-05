package com.margelo.nitro.css

import android.graphics.Matrix
import com.margelo.nitro.css.paint.Mat4
import com.margelo.nitro.css.paint.SID
import com.margelo.nitro.css.paint.StyleValue
import com.margelo.nitro.css.paint.TransformMath

/**
 * CSS Transforms 1 and 2 on an Android view, the logic of `ios/Paint/Transforms.swift`: each
 * function's CSS matrix (paint/TransformMath.kt), composed in CSS's order, around
 * `transform-origin`, as one 4×4 matrix; the view draws it as its animation matrix (API 29+): a
 * plane at z = 0 projected through the matrix (its x, y and w rows), which is what a flat layer
 * shows, perspective included.
 *
 * Differences from iOS: the `perspective` property of a parent on its children isn't drawn yet
 * (the `perspective()` function in a view's own transform is); before API 29 a transform isn't
 * drawn (reported).
 */
internal object Transforms {
  /** The transform styles a view holds. */
  class ViewTransform {
    var transform: StyleValue = StyleValue.Null
    var translate: StyleValue = StyleValue.Null
    var rotate: StyleValue = StyleValue.Null
    var scale: StyleValue = StyleValue.Null
    /** `transform-origin`: x, y, z in dp from the top left; empty is the center. */
    var origin: List<Float> = emptyList()
    var perspective: Float? = null

    fun set(style: Int, value: StyleValue): Boolean {
      when (style) {
        SID.TRANSFORM -> transform = value
        SID.TRANSLATE -> translate = value
        SID.ROTATE -> rotate = value
        SID.SCALE -> scale = value
        SID.TRANSFORM_ORIGIN -> origin = (value as? StyleValue.Numbers)?.values ?: emptyList()
        SID.PERSPECTIVE -> perspective = (value as? StyleValue.Number)?.value?.takeIf { it > 0 }
        SID.PERSPECTIVE_ORIGIN -> {}
        else -> return false
      }
      return true
    }

    /** The style as it was set (`Null`: not set). */
    fun value(style: Int): StyleValue =
      when (style) {
        SID.TRANSFORM -> transform
        SID.TRANSLATE -> translate
        SID.ROTATE -> rotate
        SID.SCALE -> scale
        SID.TRANSFORM_ORIGIN, SID.PERSPECTIVE_ORIGIN -> if (style == SID.TRANSFORM_ORIGIN && origin.isNotEmpty()) StyleValue.Numbers(origin) else StyleValue.Null
        SID.PERSPECTIVE -> perspective?.let { StyleValue.Number(it) } ?: StyleValue.Null
        else -> StyleValue.Null
      }

    /** These styles with the ones in motion at `shown`'s values. */
    fun with(shown: Map<Int, StyleValue>): ViewTransform {
      val t = ViewTransform()
      t.transform = transform
      t.translate = translate
      t.rotate = rotate
      t.scale = scale
      t.origin = origin
      t.perspective = perspective
      for ((style, value) in shown) t.set(style, value)
      return t
    }

    val isIdentity: Boolean
      get() =
        transform == StyleValue.Null && translate == StyleValue.Null && rotate == StyleValue.Null &&
          scale == StyleValue.Null

    val isEmpty: Boolean get() = isIdentity && origin.isEmpty()

    /**
     * The view's matrix (CSS Transforms 2 §6: `translate · rotate · scale · transform` around the
     * origin) for a view of `width` × `height` dp, as an Android matrix in pixels from the view's
     * top left; `null` for the identity.
     */
    fun androidMatrix(width: Float, height: Float, density: Float): Matrix? {
      if (isIdentity) return null
      val m = listOf(translate, rotate, scale, transform).map(TransformMath::matrix).reduce { a, b -> a * b }
      val ox = (origin.getOrNull(0) ?: (width / 2)).toDouble()
      val oy = (origin.getOrNull(1) ?: (height / 2)).toDouble()
      val oz = (origin.getOrNull(2) ?: 0f).toDouble()
      val d = density.toDouble()
      // In dp around the origin, then in pixels: S · T(o) · M · T(-o) · S⁻¹.
      val px =
        Mat4.scale(d, d, 1.0) * Mat4.translate(ox, oy, oz) * m * Mat4.translate(-ox, -oy, -oz) *
          Mat4.scale(1 / d, 1 / d, 1.0)
      if (px.isIdentity) return null
      val v = px.m
      // The plane z = 0: x, y and w rows, without the z column.
      val values = intArrayOf(0, 1, 3, 4, 5, 7, 12, 13, 15).map { v[it].toFloat() }.toFloatArray()
      return Matrix().apply { setValues(values) }
    }
  }
}
