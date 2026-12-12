// The matrices of CSS Transforms 1 and 2: each function's CSS matrix (column vectors, `f1 f2` =
// `f1(f2(p))`) and a value's functions composed in CSS's order. The logic of
// ios/Paint/Transforms.swift without anything of a platform (the view's side is Transforms.kt), so
// the animator can interpolate matrices on the JVM. Platform-independent.

package com.nucss.paint
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.sin
import kotlin.math.sqrt
import kotlin.math.tan

/** A 4×4 matrix, row-major, CSS's column-vector convention. */
class Mat4(val m: DoubleArray = identity()) {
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

object TransformMath {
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

  private const val DECOMPOSE_EPSILON = 1e-5

  /** Reusable scratch buffers for zero-allocation UI-thread transform composition and 2D decomposition. */
  class Scratch {
    val acc = DoubleArray(16)
    val tmp = DoubleArray(16)
    val fn = DoubleArray(16)
    val mat9 = FloatArray(9)
    /** `[translationX, translationY, rotationDeg, scaleX, scaleY]`. */
    val parts = FloatArray(5)
  }

  private fun setIdentity(m: DoubleArray) {
    m[0] = 1.0; m[1] = 0.0; m[2] = 0.0; m[3] = 0.0
    m[4] = 0.0; m[5] = 1.0; m[6] = 0.0; m[7] = 0.0
    m[8] = 0.0; m[9] = 0.0; m[10] = 1.0; m[11] = 0.0
    m[12] = 0.0; m[13] = 0.0; m[14] = 0.0; m[15] = 1.0
  }

  private fun isIdentityArray(m: DoubleArray): Boolean =
    m[0] == 1.0 && m[1] == 0.0 && m[2] == 0.0 && m[3] == 0.0 &&
      m[4] == 0.0 && m[5] == 1.0 && m[6] == 0.0 && m[7] == 0.0 &&
      m[8] == 0.0 && m[9] == 0.0 && m[10] == 1.0 && m[11] == 0.0 &&
      m[12] == 0.0 && m[13] == 0.0 && m[14] == 0.0 && m[15] == 1.0

  private fun mulInto(a: DoubleArray, b: DoubleArray, out: DoubleArray) {
    for (i in 0 until 4) {
      val row = i * 4
      val a0 = a[row]
      val a1 = a[row + 1]
      val a2 = a[row + 2]
      val a3 = a[row + 3]
      out[row] = a0 * b[0] + a1 * b[4] + a2 * b[8] + a3 * b[12]
      out[row + 1] = a0 * b[1] + a1 * b[5] + a2 * b[9] + a3 * b[13]
      out[row + 2] = a0 * b[2] + a1 * b[6] + a2 * b[10] + a3 * b[14]
      out[row + 3] = a0 * b[3] + a1 * b[7] + a2 * b[11] + a3 * b[15]
    }
  }

  private fun setTranslate(out: DoubleArray, x: Double, y: Double, z: Double) {
    setIdentity(out)
    out[3] = x
    out[7] = y
    out[11] = z
  }

  private fun setScale(out: DoubleArray, x: Double, y: Double, z: Double) {
    setIdentity(out)
    out[0] = x
    out[5] = y
    out[10] = z
  }

  private fun setRotate(out: DoubleArray, x0: Double, y0: Double, z0: Double, degrees: Double) {
    val len = sqrt(x0 * x0 + y0 * y0 + z0 * z0)
    if (len == 0.0) {
      setIdentity(out)
      return
    }
    val x = x0 / len
    val y = y0 / len
    val z = z0 / len
    val a = Math.toRadians(degrees)
    val s = sin(a / 2.0)
    val sc = s * cos(a / 2.0)
    val sq = s * s
    out[0] = 1.0 - 2.0 * (y * y + z * z) * sq
    out[1] = 2.0 * (x * y * sq - z * sc)
    out[2] = 2.0 * (x * z * sq + y * sc)
    out[3] = 0.0
    out[4] = 2.0 * (x * y * sq + z * sc)
    out[5] = 1.0 - 2.0 * (x * x + z * z) * sq
    out[6] = 2.0 * (y * z * sq - x * sc)
    out[7] = 0.0
    out[8] = 2.0 * (x * z * sq - y * sc)
    out[9] = 2.0 * (y * z * sq + x * sc)
    out[10] = 1.0 - 2.0 * (x * x + y * y) * sq
    out[11] = 0.0
    out[12] = 0.0
    out[13] = 0.0
    out[14] = 0.0
    out[15] = 1.0
  }

  private fun writeFunction(op: Int, a: List<Float>, out: DoubleArray): Boolean =
    when {
      op == 0 && a.size == 3 -> {
        setTranslate(out, a[0].toDouble(), a[1].toDouble(), a[2].toDouble())
        true
      }
      op == 1 && a.size == 3 -> {
        setScale(out, a[0].toDouble(), a[1].toDouble(), a[2].toDouble())
        true
      }
      op == 2 && a.size == 4 -> {
        setRotate(out, a[0].toDouble(), a[1].toDouble(), a[2].toDouble(), a[3].toDouble())
        true
      }
      op == 3 && a.size == 2 -> {
        setIdentity(out)
        out[1] = tan(Math.toRadians(a[0].toDouble()))
        out[4] = tan(Math.toRadians(a[1].toDouble()))
        true
      }
      op == 4 && a.size == 1 -> {
        setIdentity(out)
        val p = a[0].toDouble()
        if (p > 0.0) out[14] = -1.0 / p
        true
      }
      op == 5 && a.size == 6 -> {
        setIdentity(out)
        out[0] = a[0].toDouble()
        out[1] = a[2].toDouble()
        out[3] = a[4].toDouble()
        out[4] = a[1].toDouble()
        out[5] = a[3].toDouble()
        out[7] = a[5].toDouble()
        true
      }
      op == 6 && a.size == 16 -> {
        for (i in 0 until 16) out[i] = a[(i % 4) * 4 + i / 4].toDouble()
        true
      }
      else -> false
    }

  private fun multiplyValueInto(v: StyleValue, acc: DoubleArray, tmp: DoubleArray, fn: DoubleArray) {
    when (v) {
      is StyleValue.Transform3 -> {
        val list = v.functions
        for (i in 0 until list.size) {
          val item = list[i]
          if (writeFunction(item.op.code, item.args, fn)) {
            mulInto(acc, fn, tmp)
            tmp.copyInto(acc)
          }
        }
      }
      is StyleValue.Transform -> {
        val list = v.functions
        for (i in 0 until list.size) {
          val f = list[i]
          when (f.kind) {
            TransformFunction.Kind.TRANSLATE -> setTranslate(fn, f.a.toDouble(), f.b.toDouble(), 0.0)
            TransformFunction.Kind.SCALE -> setScale(fn, f.a.toDouble(), f.b.toDouble(), 1.0)
            TransformFunction.Kind.ROTATE -> setRotate(fn, 0.0, 0.0, 1.0, f.a.toDouble())
          }
          mulInto(acc, fn, tmp)
          tmp.copyInto(acc)
        }
      }
      else -> {}
    }
  }

  /**
   * Zero-allocation equivalent of `ViewTransform.androidMatrix` (CSS Transforms 2 §6):
   * composes `S(d, d, 1) · T(origin) · translate · rotate · scale · transform · T(-origin) · S(1/d, 1/d, 1)`
   * into [scratch.mat9] (Android `Matrix` 3×3 layout for plane `z = 0`). Returns `false` for identity.
   */
  fun composeViewMatrix9(
    translate: StyleValue,
    rotate: StyleValue,
    scale: StyleValue,
    transform: StyleValue,
    origin: List<Float>,
    widthDp: Float,
    heightDp: Float,
    density: Float,
    scratch: Scratch,
  ): Boolean {
    if (translate === StyleValue.Null && rotate === StyleValue.Null &&
      scale === StyleValue.Null && transform === StyleValue.Null
    ) {
      return false
    }
    val acc = scratch.acc
    val tmp = scratch.tmp
    val fn = scratch.fn
    setIdentity(acc)
    if (translate !== StyleValue.Null) multiplyValueInto(translate, acc, tmp, fn)
    if (rotate !== StyleValue.Null) multiplyValueInto(rotate, acc, tmp, fn)
    if (scale !== StyleValue.Null) multiplyValueInto(scale, acc, tmp, fn)
    if (transform !== StyleValue.Null) multiplyValueInto(transform, acc, tmp, fn)

    val ox = (if (origin.isNotEmpty()) origin[0] else widthDp / 2f).toDouble()
    val oy = (if (origin.size > 1) origin[1] else heightDp / 2f).toDouble()
    val oz = (if (origin.size > 2) origin[2] else 0f).toDouble()

    // Right-multiply by T(-ox, -oy, -oz).
    if (ox != 0.0 || oy != 0.0 || oz != 0.0) {
      for (r in 0 until 4) {
        val row = r * 4
        acc[row + 3] -= acc[row] * ox + acc[row + 1] * oy + acc[row + 2] * oz
      }
      // Left-multiply by T(ox, oy, oz).
      for (c in 0 until 4) {
        val w = acc[12 + c]
        if (w != 0.0) {
          acc[c] += ox * w
          acc[4 + c] += oy * w
          acc[8 + c] += oz * w
        }
      }
    }

    // Conjugate by S(d, d, 1) on the left and S(1/d, 1/d, 1) on the right.
    val d = density.toDouble()
    val invD = 1.0 / d
    acc[2] *= d
    acc[3] *= d
    acc[6] *= d
    acc[7] *= d
    acc[8] *= invD
    acc[9] *= invD
    acc[12] *= invD
    acc[13] *= invD

    if (isIdentityArray(acc)) return false
    val out9 = scratch.mat9
    out9[0] = acc[0].toFloat()
    out9[1] = acc[1].toFloat()
    out9[2] = acc[3].toFloat()
    out9[3] = acc[4].toFloat()
    out9[4] = acc[5].toFloat()
    out9[5] = acc[7].toFloat()
    out9[6] = acc[12].toFloat()
    out9[7] = acc[13].toFloat()
    out9[8] = acc[15].toFloat()
    return true
  }

  /**
   * Zero-allocation equivalent of `ViewTransformParts.of(matrix)`: decomposes an Android 3×3 matrix
   * array into `outParts = [translationX, translationY, rotationDeg, scaleX, scaleY]`, or returns
   * `false` when the matrix contains skew or perspective.
   */
  fun decompose2D(v: FloatArray, outParts: FloatArray): Boolean {
    val w = v[8].toDouble()
    if (abs(v[6]) > DECOMPOSE_EPSILON || abs(v[7]) > DECOMPOSE_EPSILON || abs(w) < DECOMPOSE_EPSILON) {
      return false
    }
    val a = v[0] / w
    val c = v[1] / w
    val b = v[3] / w
    val d = v[4] / w
    val tx = (v[2] / w).toFloat()
    val ty = (v[5] / w).toFloat()
    val sx = hypot(a, b)
    if (sx < DECOMPOSE_EPSILON) {
      if (abs(c) > DECOMPOSE_EPSILON) return false
      outParts[0] = tx
      outParts[1] = ty
      outParts[2] = 0f
      outParts[3] = 0f
      outParts[4] = d.toFloat()
      return true
    }
    val theta = atan2(b, a)
    val cs = cos(theta)
    val sn = sin(theta)
    val k = cs * c + sn * d
    val sy = -sn * c + cs * d
    if (abs(k) > DECOMPOSE_EPSILON * maxOf(1.0, abs(sx), abs(sy))) return false
    outParts[0] = tx
    outParts[1] = ty
    outParts[2] = Math.toDegrees(theta).toFloat()
    outParts[3] = sx.toFloat()
    outParts[4] = sy.toFloat()
    return true
  }

  /**
   * Resolves the effective `transform-origin` with `shown` overlaid on [baseOrigin]:
   * - absent from `shown`: keeps [baseOrigin];
   * - present as [StyleValue.Numbers]: uses its values;
   * - present as any other value (e.g. [StyleValue.Null]): resets to center (`emptyList()`), matching `ViewTransform.set`.
   */
  fun effectiveOrigin(baseOrigin: List<Float>, shown: Map<Int, StyleValue>): List<Float> {
    val shownOrigin = shown[SID.TRANSFORM_ORIGIN] ?: return baseOrigin
    return (shownOrigin as? StyleValue.Numbers)?.values ?: emptyList()
  }
}
