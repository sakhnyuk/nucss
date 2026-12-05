// A matrix between two matrices, for `transform` values whose function lists don't match: both are
// taken apart into the factors CSS Transforms 2 §11 names — perspective · translation · rotation ·
// skew · scale — each factor is interpolated (the rotation as a quaternion, along the shorter arc)
// and the matrix is put together again.
//
// Written here from that factorization, in CSS's column-vector convention (paint/TransformMath.kt):
// with N the matrix without its perspective row, N's upper 3×3 is R · K · S, found column by
// column (Gram–Schmidt), R a rotation, K a unit upper-triangular shear, S a scale.
//
// SHORTCUT: CSS has a second, two-dimensional method for matrices that stay in the plane (CSS
// Transforms 1 §11), which differs from this one where an axis is flipped; it is not ported: a 2D
// matrix is taken apart as any other, so such in-between frames can differ from a browser's.
// Platform-independent.

package com.margelo.nitro.css.motion

import com.margelo.nitro.css.paint.Mat4
import kotlin.math.abs
import kotlin.math.acos
import kotlin.math.max
import kotlin.math.sin
import kotlin.math.sqrt

internal object TransformMix {
  /** A matrix's factors. */
  class Parts(
    /** The bottom row. */
    val perspective: DoubleArray,
    val translation: DoubleArray,
    /** x, y, z, w. */
    val quaternion: DoubleArray,
    /** xy, xz, yz. */
    val skew: DoubleArray,
    val scale: DoubleArray,
  )

  /** The factors of `matrix`; `null` when it has no inverse (CSS then switches at the middle). */
  fun decompose(matrix: Mat4): Parts? {
    val w = matrix.m[15]
    if (w == 0.0) return null
    val m = DoubleArray(16) { matrix.m[it] / w }
    // N: the matrix without its perspective.
    val n = m.copyOf()
    n[12] = 0.0
    n[13] = 0.0
    n[14] = 0.0
    n[15] = 1.0
    val inverse = invert(n) ?: return null
    // The bottom row b = p · N, so p = b · N⁻¹.
    val perspective = DoubleArray(4) { j -> (0 until 4).sumOf { k -> m[12 + k] * inverse[k * 4 + j] } }
    val translation = doubleArrayOf(n[3], n[7], n[11])
    // The columns of the upper 3×3.
    val c = Array(3) { j -> doubleArrayOf(n[j], n[4 + j], n[8 + j]) }
    val scale = DoubleArray(3)
    val skew = DoubleArray(3)
    scale[0] = length(c[0])
    if (scale[0] == 0.0) return null
    c[0] = scaled(c[0], 1 / scale[0])
    skew[0] = dot(c[0], c[1])
    c[1] = combine(c[1], c[0], -skew[0])
    scale[1] = length(c[1])
    if (scale[1] == 0.0) return null
    c[1] = scaled(c[1], 1 / scale[1])
    skew[0] /= scale[1]
    skew[1] = dot(c[0], c[2])
    c[2] = combine(c[2], c[0], -skew[1])
    skew[2] = dot(c[1], c[2])
    c[2] = combine(c[2], c[1], -skew[2])
    scale[2] = length(c[2])
    if (scale[2] == 0.0) return null
    c[2] = scaled(c[2], 1 / scale[2])
    skew[1] /= scale[2]
    skew[2] /= scale[2]
    // A flip of the coordinate system goes into the scale: what is left is a rotation.
    if (dot(c[0], cross(c[1], c[2])) < 0) {
      for (i in 0 until 3) {
        scale[i] = -scale[i]
        c[i] = scaled(c[i], -1.0)
      }
    }
    return Parts(perspective, translation, quaternion(c), skew, scale)
  }

  /**
   * The rotation whose columns are `c`, as a quaternion (x, y, z, w). By the largest of w², x²,
   * y², z² (Shepperd's choice): a root of a difference near zero would turn rounding noise of
   * 1e-16 into 1e-8.
   */
  private fun quaternion(c: Array<DoubleArray>): DoubleArray {
    // R[row][col] = c[col][row].
    val r00 = c[0][0]
    val r11 = c[1][1]
    val r22 = c[2][2]
    val r21 = c[1][2]
    val r12 = c[2][1]
    val r02 = c[2][0]
    val r20 = c[0][2]
    val r10 = c[0][1]
    val r01 = c[1][0]
    val trace = r00 + r11 + r22
    return when {
      trace > 0 -> {
        val s = 2 * sqrt(trace + 1)
        doubleArrayOf((r21 - r12) / s, (r02 - r20) / s, (r10 - r01) / s, s / 4)
      }
      r00 > r11 && r00 > r22 -> {
        val s = 2 * sqrt(max(1 + r00 - r11 - r22, 0.0))
        doubleArrayOf(s / 4, (r01 + r10) / s, (r02 + r20) / s, (r21 - r12) / s)
      }
      r11 > r22 -> {
        val s = 2 * sqrt(max(1 + r11 - r00 - r22, 0.0))
        doubleArrayOf((r01 + r10) / s, s / 4, (r12 + r21) / s, (r02 - r20) / s)
      }
      else -> {
        val s = 2 * sqrt(max(1 + r22 - r00 - r11, 0.0))
        doubleArrayOf((r02 + r20) / s, (r12 + r21) / s, s / 4, (r10 - r01) / s)
      }
    }
  }

  /** The matrix of these factors. */
  fun recompose(p: Parts): Mat4 {
    val (x, y, z, w) = p.quaternion
    val rotation =
      Mat4(
        doubleArrayOf(
          1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w), 0.0,
          2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w), 0.0,
          2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y), 0.0,
          0.0, 0.0, 0.0, 1.0,
        ),
      )
    val shear = Mat4.identity()
    shear[1] = p.skew[0]
    shear[2] = p.skew[1]
    shear[6] = p.skew[2]
    val perspective = Mat4.identity()
    for (i in 0 until 4) perspective[12 + i] = p.perspective[i]
    return Mat4(perspective) * Mat4.translate(p.translation[0], p.translation[1], p.translation[2]) * rotation *
      Mat4(shear) * Mat4.scale(p.scale[0], p.scale[1], p.scale[2])
  }

  /** The factors `t` of the way from `a` to `b`. */
  fun mix(a: Parts, b: Parts, t: Double): Parts {
    fun lerp(x: DoubleArray, y: DoubleArray) = DoubleArray(x.size) { x[it] + (y[it] - x[it]) * t }
    return Parts(
      lerp(a.perspective, b.perspective), lerp(a.translation, b.translation), slerp(a.quaternion, b.quaternion, t),
      lerp(a.skew, b.skew), lerp(a.scale, b.scale),
    )
  }

  /** The matrix `t` of the way from `a` to `b`; `null` when one of them can't be taken apart. */
  fun mix(a: Mat4, b: Mat4, t: Double): Mat4? {
    val pa = decompose(a) ?: return null
    val pb = decompose(b) ?: return null
    return recompose(mix(pa, pb, t))
  }

  /** Between two rotations, along the shorter arc. */
  fun slerp(a: DoubleArray, b0: DoubleArray, t: Double): DoubleArray {
    var product = a[0] * b0[0] + a[1] * b0[1] + a[2] * b0[2] + a[3] * b0[3]
    // A quaternion and its negative are one rotation: the nearer of the two.
    val b = if (product < 0) DoubleArray(4) { -b0[it] } else b0
    product = abs(product).coerceAtMost(1.0)
    if (product > 1 - 1e-12) return DoubleArray(4) { a[it] + (b[it] - a[it]) * t }
    val theta = acos(product)
    val w = sin(t * theta) / sqrt(1 - product * product)
    val u = kotlin.math.cos(t * theta) - product * w
    return DoubleArray(4) { a[it] * u + b[it] * w }
  }

  private fun length(v: DoubleArray) = sqrt(dot(v, v))

  private fun dot(a: DoubleArray, b: DoubleArray) = a[0] * b[0] + a[1] * b[1] + a[2] * b[2]

  private fun scaled(v: DoubleArray, k: Double) = doubleArrayOf(v[0] * k, v[1] * k, v[2] * k)

  /** `a + k · b`. */
  private fun combine(a: DoubleArray, b: DoubleArray, k: Double) = doubleArrayOf(a[0] + k * b[0], a[1] + k * b[1], a[2] + k * b[2])

  private fun cross(a: DoubleArray, b: DoubleArray) =
    doubleArrayOf(a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])

  /** The inverse of a 4×4 matrix (row-major) by Gauss–Jordan elimination; `null` when it has none. */
  fun invert(m: DoubleArray): DoubleArray? {
    val a = Array(4) { r -> DoubleArray(8) { c -> if (c < 4) m[r * 4 + c] else if (c - 4 == r) 1.0 else 0.0 } }
    for (col in 0 until 4) {
      var pivot = col
      for (r in col + 1 until 4) if (abs(a[r][col]) > abs(a[pivot][col])) pivot = r
      if (abs(a[pivot][col]) < 1e-12) return null
      val t = a[col]
      a[col] = a[pivot]
      a[pivot] = t
      val d = a[col][col]
      for (c in 0 until 8) a[col][c] /= d
      for (r in 0 until 4) {
        if (r == col) continue
        val f = a[r][col]
        if (f == 0.0) continue
        for (c in 0 until 8) a[r][c] -= f * a[col][c]
      }
    }
    return DoubleArray(16) { a[it / 4][4 + it % 4] }
  }
}
