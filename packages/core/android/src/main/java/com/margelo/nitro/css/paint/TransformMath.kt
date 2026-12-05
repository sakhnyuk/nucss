// The matrices of CSS Transforms 1 and 2: each function's CSS matrix (column vectors, `f1 f2` =
// `f1(f2(p))`) and a value's functions composed in CSS's order. The logic of
// ios/Paint/Transforms.swift without anything of a platform (the view's side is Transforms.kt), so
// the animator can interpolate matrices on the JVM. Platform-independent.

package com.margelo.nitro.css.paint

import kotlin.math.cos
import kotlin.math.sin
import kotlin.math.sqrt
import kotlin.math.tan

/** A 4×4 matrix, row-major, CSS's column-vector convention. */
internal class Mat4(val m: DoubleArray = identity()) {
  operator fun times(o: Mat4): Mat4 {
    val r = DoubleArray(16)
    for (i in 0 until 4) for (j in 0 until 4) {
      var s = 0.0
      for (k in 0 until 4) s += m[i * 4 + k] * o.m[k * 4 + j]
      r[i * 4 + j] = s
    }
    return Mat4(r)
  }

  val isIdentity: Boolean get() = m.contentEquals(identity())

  /** Nothing of it leaves the plane: what a 2D `matrix()` can say. */
  val is2D: Boolean
    get() =
      m[2] == 0.0 && m[6] == 0.0 && m[8] == 0.0 && m[9] == 0.0 && m[10] == 1.0 && m[11] == 0.0 &&
        m[12] == 0.0 && m[13] == 0.0 && m[14] == 0.0 && m[15] == 1.0

  companion object {
    fun identity() = doubleArrayOf(1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0)

    fun translate(x: Double, y: Double, z: Double) =
      Mat4(doubleArrayOf(1.0, 0.0, 0.0, x, 0.0, 1.0, 0.0, y, 0.0, 0.0, 1.0, z, 0.0, 0.0, 0.0, 1.0))

    fun scale(x: Double, y: Double, z: Double) =
      Mat4(doubleArrayOf(x, 0.0, 0.0, 0.0, 0.0, y, 0.0, 0.0, 0.0, 0.0, z, 0.0, 0.0, 0.0, 0.0, 1.0))

    /** CSS Transforms 2 `rotate3d()`: positive angles turn clockwise as seen on screen (y down). */
    fun rotate(x0: Double, y0: Double, z0: Double, degrees: Double): Mat4 {
      val len = sqrt(x0 * x0 + y0 * y0 + z0 * z0)
      if (len == 0.0) return Mat4()
      val x = x0 / len
      val y = y0 / len
      val z = z0 / len
      val a = Math.toRadians(degrees)
      val s = sin(a / 2)
      val sc = s * cos(a / 2)
      val sq = s * s
      return Mat4(
        doubleArrayOf(
          1 - 2 * (y * y + z * z) * sq, 2 * (x * y * sq - z * sc), 2 * (x * z * sq + y * sc), 0.0,
          2 * (x * y * sq + z * sc), 1 - 2 * (x * x + z * z) * sq, 2 * (y * z * sq - x * sc), 0.0,
          2 * (x * z * sq - y * sc), 2 * (y * z * sq + x * sc), 1 - 2 * (x * x + y * y) * sq, 0.0,
          0.0, 0.0, 0.0, 1.0,
        ),
      )
    }
  }
}

internal object TransformMath {
  /** One function of a `Transform3` value; `null` for an unknown op or a wrong count. */
  fun function(op: Int, a: List<Float>): Mat4? {
    fun d(i: Int) = a[i].toDouble()
    return when {
      op == 0 && a.size == 3 -> Mat4.translate(d(0), d(1), d(2))
      op == 1 && a.size == 3 -> Mat4.scale(d(0), d(1), d(2))
      op == 2 && a.size == 4 -> Mat4.rotate(d(0), d(1), d(2), d(3))
      op == 3 && a.size == 2 -> {
        val m = Mat4.identity()
        m[1] = tan(Math.toRadians(d(0)))
        m[4] = tan(Math.toRadians(d(1)))
        Mat4(m)
      }
      op == 4 && a.size == 1 -> {
        val m = Mat4.identity()
        if (d(0) > 0) m[14] = -1 / d(0)
        Mat4(m)
      }
      op == 5 && a.size == 6 ->
        Mat4(doubleArrayOf(d(0), d(2), 0.0, d(4), d(1), d(3), 0.0, d(5), 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0))
      // matrix3d, column-major as CSS writes it.
      op == 6 && a.size == 16 -> Mat4(DoubleArray(16) { d((it % 4) * 4 + it / 4) })
      else -> null
    }
  }

  /** A `transform` (or `translate` / `rotate` / `scale`) value as one matrix. */
  fun matrix(v: StyleValue): Mat4 =
    when (v) {
      is StyleValue.Transform3 ->
        v.functions.mapNotNull { function(it.op.code, it.args) }.fold(Mat4()) { acc, f -> acc * f }
      is StyleValue.Transform ->
        v.functions.fold(Mat4()) { acc, f ->
          acc *
            when (f.kind) {
              TransformFunction.Kind.TRANSLATE -> Mat4.translate(f.a.toDouble(), f.b.toDouble(), 0.0)
              TransformFunction.Kind.SCALE -> Mat4.scale(f.a.toDouble(), f.b.toDouble(), 1.0)
              TransformFunction.Kind.ROTATE -> Mat4.rotate(0.0, 0.0, 1.0, f.a.toDouble())
            }
        }
      else -> Mat4()
    }

  /** A matrix as a `matrix3d()` function's arguments (column-major). */
  fun matrix3dArgs(m: Mat4): List<Float> = List(16) { m.m[(it % 4) * 4 + it / 4].toFloat() }
}
