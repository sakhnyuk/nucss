// The Kotlin side of ios/Paint/ColorMath.swift.
//
// The color math of CSS Color 4 and 5, the same as `css_compiler::color`: conversions
// between every color space CSS names, gamut mapping (CSS Color 4 §13.2), `color-mix()` (CSS
// Color 5 §2) and the channel programs of relative colors (CSS Color 5 §4). The host evaluates
// `Mix` and `From` with it; `color-vectors.json` proves it against the core's.
//
// Numbers are `Double`; the matrices are CSS Color 4's sample code (§18), digits as written there
// and in color.rs. Swift's labeled tuples are small data classes here (`ColorInSpace`,
// `ModelSpace`, `Pair`). Platform-independent: Kotlin stdlib and java.* only.

package com.margelo.nitro.css.paint

import kotlin.math.abs
import kotlin.math.acos
import kotlin.math.asin
import kotlin.math.atan
import kotlin.math.atan2
import kotlin.math.cbrt
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.ln
import kotlin.math.pow
import kotlin.math.sin
import kotlin.math.sqrt
import kotlin.math.tan
import kotlin.math.truncate

/**
 * A color space by its code on the wire: of `color-mix()`, of a gradient's interpolation, of
 * `color()`.
 */
internal enum class ColorSpaceCode(val code: Int) {
  SRGB(0),
  SRGB_LINEAR(1),
  OKLAB(2),
  OKLCH(3),
  LAB(4),
  LCH(5),
  HSL(6),
  HWB(7),
  XYZ_D65(8),
  XYZ_D50(9),
  DISPLAY_P3(10),
  A98_RGB(11),
  PROPHOTO_RGB(12),
  REC2020(13);

  companion object {
    /**
     * The space of a wire code; a code this version doesn't know is taken as XYZ D65, as the core
     * takes it (its channels pass through unconverted).
     */
    fun fromWire(code: Int): ColorSpaceCode = entries.firstOrNull { it.code == code } ?: XYZ_D65
  }
}

/** The hue interpolation method of a polar space (CSS Color 4 §12.4), by its wire code. */
internal enum class HueMethod(val code: Int) {
  SHORTER(0),
  LONGER(1),
  INCREASING(2),
  DECREASING(3);

  companion object {
    /** The method of a wire code; a code this version doesn't know is `SHORTER`, as in the core. */
    fun fromWire(code: Int): HueMethod = entries.firstOrNull { it.code == code } ?: SHORTER
  }
}

/** The function of a relative color (CSS Color 5 §4): what its channels are. */
internal sealed class ColorModel {
  /** `rgb()`: r, g, b 0–255. */
  data object Rgb : ColorModel()

  /** `hsl()`: h in degrees, s and l 0–100. */
  data object Hsl : ColorModel()

  /** `hwb()`: h in degrees, w and b 0–100. */
  data object Hwb : ColorModel()

  /** `lab()`: l 0–100, a and b. */
  data object Lab : ColorModel()

  /** `lch()`: l 0–100, c, h in degrees. */
  data object Lch : ColorModel()

  /** `oklab()`: l 0–1, a and b. */
  data object Oklab : ColorModel()

  /** `oklch()`: l 0–1, c, h in degrees. */
  data object Oklch : ColorModel()

  /** `color(<space> …)`: the space's channels, 0–1. */
  data class Color(val space: ColorSpaceCode) : ColorModel()

  /** The code on the wire. */
  val code: Int
    get() = when (this) {
      Rgb -> 0
      Hsl -> 1
      Hwb -> 2
      Lab -> 3
      Lch -> 4
      Oklab -> 5
      Oklch -> 6
      is Color -> COLOR_BASE + space.code
    }

  companion object {
    /** `color(<space>)` is `16 +` the space's code. */
    const val COLOR_BASE = 16

    /** The model of a wire code; `null` for a code this version doesn't know (7–15). */
    fun fromCode(code: Int): ColorModel? = when {
      code == 0 -> Rgb
      code == 1 -> Hsl
      code == 2 -> Hwb
      code == 3 -> Lab
      code == 4 -> Lch
      code == 5 -> Oklab
      code == 6 -> Oklch
      code >= COLOR_BASE -> Color(ColorSpaceCode.fromWire(code - COLOR_BASE))
      else -> null
    }
  }
}

/**
 * One instruction of a channel program (`From`): a postfix program over the origin's
 * channels in the function's model.
 */
internal sealed class ProgramOp {
  /** Push the origin's channel: 0–2 the color's, 3 its alpha (code 0, then the index). */
  data class Channel(val index: Int) : ProgramOp()

  /** Push a number (code 1, then the `f32`). */
  data class Number(val value: Float) : ProgramOp()

  /** Pop the operands of an operation (codes 2–26) and push its result. */
  data class Op(val code: Int) : ProgramOp()
}

/**
 * Three channels and an alpha; a channel may be missing (`none`, a powerless hue). Equality is
 * IEEE's, as Swift's `==` of `Double` (0 equals -0, NaN equals nothing).
 */
internal class ColorChannels(c: List<Double?>, val alpha: Double?) {
  /** Always three channels. */
  val c: List<Double?>

  init {
    require(c.size == 3) { "a color has three channels" }
    this.c = c.toList()
  }

  constructor(c0: Double, c1: Double, c2: Double, alpha: Double) : this(listOf(c0, c1, c2), alpha)

  /** The channels with a missing one as 0 (CSS: `none` is 0 where a value is needed). */
  val values: DoubleArray get() = DoubleArray(3) { c[it] ?: 0.0 }

  /** The alpha with a missing one as 0. */
  val alphaValue: Double get() = alpha ?: 0.0

  override fun equals(other: Any?): Boolean {
    if (other !is ColorChannels) return false
    return (0 until 3).all { sameOptional(c[it], other.c[it]) } && sameOptional(alpha, other.alpha)
  }

  override fun hashCode(): Int {
    // + 0.0 makes -0 hash as 0, which it equals.
    var h = 0
    for (v in c + alpha) h = 31 * h + (v?.let { (it + 0.0).hashCode() } ?: 0)
    return h
  }

  override fun toString(): String = "ColorChannels(c=$c, alpha=$alpha)"

  private companion object {
    fun sameOptional(x: Double?, y: Double?): Boolean =
      if (x == null || y == null) x == null && y == null else x.toDouble() == y.toDouble()
  }
}

/** A color's space and its channels in it. */
internal data class ColorInSpace(val space: ColorSpaceCode, val channels: ColorChannels)

/**
 * What a computed color is on the wire: sRGB 8-bit when it fits sRGB, else display-p3 mapped into
 * its gamut.
 */
internal sealed class ColorWire {
  /** Each channel 0–255. */
  data class Rgba(val r: Int, val g: Int, val b: Int, val a: Int) : ColorWire()

  /** display-p3, gamma-encoded, 0–1, straight alpha. */
  data class P3(val r: Double, val g: Double, val b: Double, val a: Double) : ColorWire()
}

/** The color math: every function of `css_compiler::color`. */
internal object ColorMath {
  /** The space of a relative color's function, the scale to the space's channels, the percentages' factors. */
  data class ModelSpace(val space: ColorSpaceCode, val scale: DoubleArray, val percent: DoubleArray)

  fun mul(m: Array<DoubleArray>, v: DoubleArray): DoubleArray = doubleArrayOf(
    m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
    m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
    m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
  )

  private inline fun DoubleArray.map3(f: (Double) -> Double): DoubleArray = DoubleArray(size) { f(this[it]) }

  val srgbToXYZ: Array<DoubleArray> = arrayOf(
    doubleArrayOf(0.41239079926595934, 0.357584339383878, 0.1804807884018343),
    doubleArrayOf(0.21263900587151027, 0.715168678767756, 0.07219231536073371),
    doubleArrayOf(0.01933081871559182, 0.11919477979462598, 0.9505321522496607),
  )
  val xyzToSRGB: Array<DoubleArray> = arrayOf(
    doubleArrayOf(3.2409699419045226, -1.537383177570094, -0.4986107602930034),
    doubleArrayOf(-0.9692436362808796, 1.8759675015077202, 0.04155505740717559),
    doubleArrayOf(0.05563007969699366, -0.20397695888897652, 1.0569715142428786),
  )
  val p3ToXYZ: Array<DoubleArray> = arrayOf(
    doubleArrayOf(0.4865709486482162, 0.26566769316909306, 0.1982172852343625),
    doubleArrayOf(0.2289745640697488, 0.6917385218365064, 0.079286914093745),
    doubleArrayOf(0.0, 0.04511338185890264, 1.043944368900976),
  )
  val xyzToP3: Array<DoubleArray> = arrayOf(
    doubleArrayOf(2.493496911941425, -0.9313836179191239, -0.40271078445071684),
    doubleArrayOf(-0.8294889695615747, 1.7626640603183463, 0.023624685841943577),
    doubleArrayOf(0.03584583024378447, -0.07617238926804182, 0.9568845240076872),
  )
  val a98ToXYZ: Array<DoubleArray> = arrayOf(
    doubleArrayOf(0.5766690429101305, 0.1855582379065463, 0.1882286462349947),
    doubleArrayOf(0.29734497525053605, 0.6273635662554661, 0.07529145849399788),
    doubleArrayOf(0.02703136138641234, 0.07068885253582723, 0.9913375368376388),
  )
  val xyzToA98: Array<DoubleArray> = arrayOf(
    doubleArrayOf(2.0415879038107465, -0.5650069742788596, -0.34473135077832956),
    doubleArrayOf(-0.9692436362808795, 1.8759675015077202, 0.04155505740717557),
    doubleArrayOf(0.013444280632031142, -0.11836239223101838, 1.0151749943912054),
  )
  val prophotoToXYZ50: Array<DoubleArray> = arrayOf(
    doubleArrayOf(0.7977666449006423, 0.13518129740053308, 0.0313477341283922),
    doubleArrayOf(0.2880748288194013, 0.711835234241873, 0.00008993693872564),
    doubleArrayOf(0.0, 0.0, 0.8251046025104602),
  )
  val xyz50ToProphoto: Array<DoubleArray> = arrayOf(
    doubleArrayOf(1.3457868816471583, -0.25557208737979464, -0.05110186497554526),
    doubleArrayOf(-0.5446307051249019, 1.5082477428451468, 0.02052744743642139),
    doubleArrayOf(0.0, 0.0, 1.2119675456389452),
  )
  val rec2020ToXYZ: Array<DoubleArray> = arrayOf(
    doubleArrayOf(0.6369580483012914, 0.14461690358620832, 0.1688809751641721),
    doubleArrayOf(0.2627002120112671, 0.6779980715188708, 0.05930171646986196),
    doubleArrayOf(0.0, 0.028072693049087428, 1.060985057710791),
  )
  val xyzToRec2020: Array<DoubleArray> = arrayOf(
    doubleArrayOf(1.716651187971268, -0.355670783776392, -0.253366281373660),
    doubleArrayOf(-0.666684351832489, 1.616481236634939, 0.0157685458139111),
    doubleArrayOf(0.017639857445311, -0.042770613257809, 0.942103121235474),
  )
  val d65ToD50: Array<DoubleArray> = arrayOf(
    doubleArrayOf(1.0479298208405488, 0.022946793341019088, -0.05019222954313557),
    doubleArrayOf(0.029627815688159344, 0.990434484573249, -0.01707382502938514),
    doubleArrayOf(-0.009243058152591178, 0.015055144896577895, 0.7518742899580008),
  )
  val d50ToD65: Array<DoubleArray> = arrayOf(
    doubleArrayOf(0.9554734527042182, -0.023098536874261423, 0.0632593086610217),
    doubleArrayOf(-0.028369706963208136, 1.0099954580058226, 0.021041398966943008),
    doubleArrayOf(0.012314001688319899, -0.020507696433477912, 1.3303659366080753),
  )
  val xyzToLMS: Array<DoubleArray> = arrayOf(
    doubleArrayOf(0.8190224379967030, 0.3619062600528904, -0.1288737815209879),
    doubleArrayOf(0.0329836539323885, 0.9292868615863434, 0.0361446663506424),
    doubleArrayOf(0.0481771893596242, 0.2642395317527308, 0.6335478284694309),
  )
  val lmsToOklab: Array<DoubleArray> = arrayOf(
    doubleArrayOf(0.2104542683093140, 0.7936177747023054, -0.0040720430116193),
    doubleArrayOf(1.9779985324311684, -2.4285922420485799, 0.4505937096174110),
    doubleArrayOf(0.0259040424655478, 0.7827717124575296, -0.8086757549230774),
  )
  val oklabToLMS: Array<DoubleArray> = arrayOf(
    doubleArrayOf(1.0, 0.3963377773761749, 0.2158037573099136),
    doubleArrayOf(1.0, -0.1055613458156586, -0.0638541728258133),
    doubleArrayOf(1.0, -0.0894841775298119, -1.2914855480194092),
  )
  val lmsToXYZ: Array<DoubleArray> = arrayOf(
    doubleArrayOf(1.2268798758459243, -0.5578149944602171, 0.2813910456659647),
    doubleArrayOf(-0.0405757452148008, 1.1122868032803170, -0.0717110580655164),
    doubleArrayOf(-0.0763729366746601, -0.4214933324022432, 1.5869240198367816),
  )
  val d50White: DoubleArray = doubleArrayOf(0.3457 / 0.3585, 1.0, (1.0 - 0.3457 - 0.3585) / 0.3585)

  // MARK: Rust's f64 semantics

  /** `f64::signum`: 1 for +0 and above, -1 for -0 and below, NaN for NaN. */
  fun signum(v: Double): Double {
    if (v.isNaN()) return Double.NaN
    return Math.copySign(1.0, v)
  }

  /** `f64::rem_euclid`: the remainder, never negative. */
  fun remEuclid(v: Double, rhs: Double): Double {
    val r = v % rhs
    return if (r < 0) r + abs(rhs) else r
  }

  /** `f64::clamp`: NaN stays NaN. */
  fun clamp(v: Double, lo: Double, hi: Double): Double {
    var x = v
    if (x < lo) x = lo
    if (x > hi) x = hi
    return x
  }

  /** `f64::min` / `f64::max`: a NaN operand gives the other (Swift's `Double.minimum` / `maximum`). */
  fun fmin(a: Double, b: Double): Double = if (a <= b || b.isNaN()) a else b

  fun fmax(a: Double, b: Double): Double = if (a > b || b.isNaN()) a else b

  fun toDegrees(v: Double): Double = v * (180.0 / Math.PI)

  fun toRadians(v: Double): Double = v * (Math.PI / 180.0)

  /** Swift's `rounded()`: to the nearest, half away from zero, as Rust's `f64::round`. */
  fun roundHalfAway(v: Double): Double {
    val t = truncate(v)
    return if (abs(v - t) >= 0.5) t + Math.copySign(1.0, v) else t
  }

  // MARK: Transfer functions

  fun srgbLin(c: Double): Double {
    val a = abs(c)
    return if (a <= 0.04045) c / 12.92 else signum(c) * ((a + 0.055) / 1.055).pow(2.4)
  }

  fun srgbGam(c: Double): Double {
    val a = abs(c)
    return if (a > 0.0031308) signum(c) * (1.055 * a.pow(1.0 / 2.4) - 0.055) else 12.92 * c
  }

  fun a98Lin(c: Double): Double = signum(c) * abs(c).pow(563.0 / 256.0)

  fun a98Gam(c: Double): Double = signum(c) * abs(c).pow(256.0 / 563.0)

  fun prophotoLin(c: Double): Double {
    val a = abs(c)
    return if (a <= 16.0 / 512.0) c / 16.0 else signum(c) * a.pow(1.8)
  }

  fun prophotoGam(c: Double): Double {
    val a = abs(c)
    return if (a >= 1.0 / 512.0) signum(c) * a.pow(1.0 / 1.8) else 16.0 * c
  }

  const val REC_A: Double = 1.09929682680944
  const val REC_B: Double = 0.018053968510807

  fun rec2020Lin(c: Double): Double {
    val a = abs(c)
    return if (a < REC_B * 4.5) c / 4.5 else signum(c) * ((a + REC_A - 1.0) / REC_A).pow(1.0 / 0.45)
  }

  fun rec2020Gam(c: Double): Double {
    val a = abs(c)
    return if (a > REC_B) signum(c) * (REC_A * a.pow(0.45) - (REC_A - 1.0)) else 4.5 * c
  }

  // MARK: Lab, OKLab, polar, HSL, HWB

  const val LAB_K: Double = 24389.0 / 27.0
  const val LAB_E: Double = 216.0 / 24389.0

  fun labToXYZ50(lab: DoubleArray): DoubleArray {
    val l = lab[0]
    val a = lab[1]
    val b = lab[2]
    val f1 = (l + 16.0) / 116.0
    val f0 = a / 500.0 + f1
    val f2 = f1 - b / 200.0
    val x = if (f0 * f0 * f0 > LAB_E) f0 * f0 * f0 else (116.0 * f0 - 16.0) / LAB_K
    val y = if (l > LAB_K * LAB_E) f1 * f1 * f1 else l / LAB_K
    val z = if (f2 * f2 * f2 > LAB_E) f2 * f2 * f2 else (116.0 * f2 - 16.0) / LAB_K
    return doubleArrayOf(x * d50White[0], y * d50White[1], z * d50White[2])
  }

  fun xyz50ToLab(xyz: DoubleArray): DoubleArray {
    fun f(v: Double): Double = if (v > LAB_E) cbrt(v) else (LAB_K * v + 16.0) / 116.0
    val x = f(xyz[0] / d50White[0])
    val y = f(xyz[1] / d50White[1])
    val z = f(xyz[2] / d50White[2])
    return doubleArrayOf(116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z))
  }

  fun oklabToXYZ(lab: DoubleArray): DoubleArray {
    val lms = mul(oklabToLMS, lab).map3 { it * it * it }
    return mul(lmsToXYZ, lms)
  }

  fun xyzToOklab(xyz: DoubleArray): DoubleArray {
    val lms = mul(xyzToLMS, xyz).map3 { cbrt(it) }
    return mul(lmsToOklab, lms)
  }

  fun toPolar(lab: DoubleArray): DoubleArray {
    val l = lab[0]
    val a = lab[1]
    val b = lab[2]
    val c = sqrt(a * a + b * b)
    val h = remEuclid(toDegrees(atan2(b, a)), 360.0)
    return doubleArrayOf(l, c, h)
  }

  fun fromPolar(lch: DoubleArray): DoubleArray {
    val r = toRadians(lch[2])
    return doubleArrayOf(lch[0], lch[1] * cos(r), lch[1] * sin(r))
  }

  /** HSL (s, l 0–100) from sRGB (0–1). */
  fun srgbToHSL(rgb: DoubleArray): DoubleArray {
    val r = rgb[0]
    val g = rgb[1]
    val b = rgb[2]
    val mx = fmax(fmax(r, g), b)
    val mn = fmin(fmin(r, g), b)
    val l = (mx + mn) / 2.0
    val d = mx - mn
    var h = 0.0
    var s = 0.0
    if (d != 0.0) {
      s = if (l == 0.0 || l == 1.0) 0.0 else (mx - l) / fmin(l, 1.0 - l)
      h = if (mx == r) {
        (g - b) / d + (if (g < b) 6.0 else 0.0)
      } else if (mx == g) {
        (b - r) / d + 2.0
      } else {
        (r - g) / d + 4.0
      }
      h *= 60.0
    }
    // A negative saturation (an out-of-gamut color) flips the hue (CSS Color 4 §18).
    if (s < 0.0) {
      h += 180.0
      s = abs(s)
    }
    return doubleArrayOf(remEuclid(h, 360.0), s * 100.0, l * 100.0)
  }

  fun hslToSRGB(hsl: DoubleArray): DoubleArray {
    val s = hsl[1] / 100.0
    val l = hsl[2] / 100.0
    val h = remEuclid(hsl[0], 360.0)
    fun f(n: Double): Double {
      val k = (n + h / 30.0) % 12.0
      val a = s * fmin(l, 1.0 - l)
      return l - a * clamp(fmin(k - 3.0, 9.0 - k), -1.0, 1.0)
    }
    return doubleArrayOf(f(0.0), f(8.0), f(4.0))
  }

  fun hwbToSRGB(hwb: DoubleArray): DoubleArray {
    val w = hwb[1] / 100.0
    val b = hwb[2] / 100.0
    if (w + b >= 1.0) {
      val g = w / (w + b)
      return doubleArrayOf(g, g, g)
    }
    return hslToSRGB(doubleArrayOf(hwb[0], 100.0, 50.0)).map3 { it * (1.0 - w - b) + w }
  }

  fun srgbToHWB(rgb: DoubleArray): DoubleArray {
    val h = srgbToHSL(rgb)[0]
    val w = fmin(fmin(rgb[0], rgb[1]), rgb[2])
    val b = 1.0 - fmax(fmax(rgb[0], rgb[1]), rgb[2])
    return doubleArrayOf(h, w * 100.0, b * 100.0)
  }

  // MARK: Conversion

  /** The channels of `space` as XYZ D65. */
  fun toXYZ(space: ColorSpaceCode, c: DoubleArray): DoubleArray = when (space) {
    ColorSpaceCode.SRGB -> mul(srgbToXYZ, c.map3 { srgbLin(it) })
    ColorSpaceCode.SRGB_LINEAR -> mul(srgbToXYZ, c)
    ColorSpaceCode.DISPLAY_P3 -> mul(p3ToXYZ, c.map3 { srgbLin(it) })
    ColorSpaceCode.A98_RGB -> mul(a98ToXYZ, c.map3 { a98Lin(it) })
    ColorSpaceCode.PROPHOTO_RGB -> mul(d50ToD65, mul(prophotoToXYZ50, c.map3 { prophotoLin(it) }))
    ColorSpaceCode.REC2020 -> mul(rec2020ToXYZ, c.map3 { rec2020Lin(it) })
    ColorSpaceCode.XYZ_D50 -> mul(d50ToD65, c)
    ColorSpaceCode.LAB -> mul(d50ToD65, labToXYZ50(c))
    ColorSpaceCode.LCH -> mul(d50ToD65, labToXYZ50(fromPolar(c)))
    ColorSpaceCode.OKLAB -> oklabToXYZ(c)
    ColorSpaceCode.OKLCH -> oklabToXYZ(fromPolar(c))
    ColorSpaceCode.HSL -> mul(srgbToXYZ, hslToSRGB(c).map3 { srgbLin(it) })
    ColorSpaceCode.HWB -> mul(srgbToXYZ, hwbToSRGB(c).map3 { srgbLin(it) })
    ColorSpaceCode.XYZ_D65 -> c
  }

  /** XYZ D65 as the channels of `space`. */
  fun fromXYZ(space: ColorSpaceCode, xyz: DoubleArray): DoubleArray = when (space) {
    ColorSpaceCode.SRGB -> mul(xyzToSRGB, xyz).map3 { srgbGam(it) }
    ColorSpaceCode.SRGB_LINEAR -> mul(xyzToSRGB, xyz)
    ColorSpaceCode.DISPLAY_P3 -> mul(xyzToP3, xyz).map3 { srgbGam(it) }
    ColorSpaceCode.A98_RGB -> mul(xyzToA98, xyz).map3 { a98Gam(it) }
    ColorSpaceCode.PROPHOTO_RGB -> mul(xyz50ToProphoto, mul(d65ToD50, xyz)).map3 { prophotoGam(it) }
    ColorSpaceCode.REC2020 -> mul(xyzToRec2020, xyz).map3 { rec2020Gam(it) }
    ColorSpaceCode.XYZ_D50 -> mul(d65ToD50, xyz)
    ColorSpaceCode.LAB -> xyz50ToLab(mul(d65ToD50, xyz))
    ColorSpaceCode.LCH -> toPolar(xyz50ToLab(mul(d65ToD50, xyz)))
    ColorSpaceCode.OKLAB -> xyzToOklab(xyz)
    ColorSpaceCode.OKLCH -> toPolar(xyzToOklab(xyz))
    ColorSpaceCode.HSL -> srgbToHSL(mul(xyzToSRGB, xyz).map3 { srgbGam(it) })
    ColorSpaceCode.HWB -> srgbToHWB(mul(xyzToSRGB, xyz).map3 { srgbGam(it) })
    ColorSpaceCode.XYZ_D65 -> xyz
  }

  /**
   * Converts channels between spaces; a powerless hue of the result is missing (CSS Color 4 §4.4:
   * an achromatic color's hue).
   */
  fun convert(c: ColorChannels, from: ColorSpaceCode, to: ColorSpaceCode): ColorChannels {
    if (from == to) return c
    val out = fromXYZ(to, toXYZ(from, c.values))
    val ch = MutableList<Double?>(3) { out[it] }
    val h = hueIndex(to)
    if (h != null) {
      val chroma: Double = when (to) {
        ColorSpaceCode.HSL -> out[1]
        ColorSpaceCode.HWB -> 100.0 - out[1] - out[2]
        ColorSpaceCode.LCH -> out[1]
        else -> out[1] * 100.0
      }
      if (abs(chroma) < 1e-4 * (if (to == ColorSpaceCode.LCH) 100.0 else 1.0)) {
        ch[h] = null
      }
    }
    return ColorChannels(ch, c.alpha)
  }

  /** The index of the hue channel of a polar space. */
  fun hueIndex(space: ColorSpaceCode): Int? = when (space) {
    ColorSpaceCode.HSL, ColorSpaceCode.HWB -> 0
    ColorSpaceCode.LCH, ColorSpaceCode.OKLCH -> 2
    else -> null
  }

  // MARK: Gamut mapping and the wire

  /** Whether RGB channels (0–1) are inside the gamut, with CSS's tolerance for rounding. */
  fun inUnit(c: DoubleArray): Boolean = c.all { it >= -1e-5 && it <= 1.0 + 1e-5 }

  /** The ΔE of OKLab (CSS Color 4 §13.1.3). */
  fun deltaEOK(a: DoubleArray, b: DoubleArray): Double {
    val d0 = a[0] - b[0]
    val d1 = a[1] - b[1]
    val d2 = a[2] - b[2]
    return sqrt(d0 * d0 + d1 * d1 + d2 * d2)
  }

  /**
   * CSS Color 4 §13.2's gamut mapping into `dest` (an RGB space): chroma reduced in OKLCh until the
   * clipped color is within a just-noticeable difference. The result's channels are in `dest`, 0–1.
   */
  fun gamutMap(xyz: DoubleArray, dest: ColorSpaceCode): DoubleArray {
    val jnd = 0.02
    val eps = 0.0001
    fun clip(c: DoubleArray): DoubleArray = c.map3 { clamp(it, 0.0, 1.0) }
    val direct = fromXYZ(dest, xyz)
    if (inUnit(direct)) return clip(direct)
    val origin = toPolar(xyzToOklab(xyz))
    if (origin[0] >= 1.0) return doubleArrayOf(1.0, 1.0, 1.0)
    if (origin[0] <= 0.0) return doubleArrayOf(0.0, 0.0, 0.0)
    fun inDest(lch: DoubleArray): Boolean = inUnit(fromXYZ(dest, oklabToXYZ(fromPolar(lch))))
    fun clippedOf(lch: DoubleArray): DoubleArray = clip(fromXYZ(dest, oklabToXYZ(fromPolar(lch))))
    fun oklabOf(c: DoubleArray): DoubleArray = xyzToOklab(toXYZ(dest, c))
    var clipped = clippedOf(origin)
    if (deltaEOK(oklabOf(clipped), fromPolar(origin)) < jnd) return clipped
    var mn = 0.0
    var mx = origin[1]
    var minIn = true
    while (mx - mn > eps) {
      val chroma = (mn + mx) / 2.0
      val current = doubleArrayOf(origin[0], chroma, origin[2])
      if (minIn && inDest(current)) {
        mn = chroma
        continue
      }
      clipped = clippedOf(current)
      val e = deltaEOK(oklabOf(clipped), fromPolar(current))
      if (e < jnd) {
        if (jnd - e < eps) return clipped
        minIn = false
        mn = chroma
      } else {
        mx = chroma
      }
    }
    return clipped
  }

  /**
   * The wire form of a color of `space`: `Rgba` within half a step of 8-bit sRGB, else `P3` mapped
   * into display-p3's gamut.
   */
  fun toWire(space: ColorSpaceCode, c: ColorChannels): ColorWire {
    val a = clamp(c.alphaValue, 0.0, 1.0)
    val xyz = toXYZ(space, c.values)
    val srgb = fromXYZ(ColorSpaceCode.SRGB, xyz)
    // Snapped to a millionth first: `90.49999999` from float noise is the `90.5` CSS means, which
    // rounds up, as browsers serialize it. Rounded half away from zero, as Rust rounds; the cast
    // saturates as Rust's `as u8` does (NaN is 0).
    fun u8Of(v: Double): Int {
      val r = roundHalfAway(roundHalfAway(clamp(v, 0.0, 1.0) * 255.0 * 1e6) / 1e6)
      if (r.isNaN()) return 0
      return clamp(r, 0.0, 255.0).toInt()
    }
    val half = 0.5 / 255.0
    if (srgb.all { it >= -half && it <= 1.0 + half }) {
      return ColorWire.Rgba(u8Of(srgb[0]), u8Of(srgb[1]), u8Of(srgb[2]), u8Of(a))
    }
    val p3 = gamutMap(xyz, ColorSpaceCode.DISPLAY_P3)
    return ColorWire.P3(p3[0], p3[1], p3[2], a)
  }

  /** sRGB 8-bit (`Rgba`) as channels; each 0–255. */
  fun srgb8(r: Int, g: Int, b: Int, a: Int): ColorChannels {
    fun f(v: Int): Double = v.toDouble() / 255.0
    return ColorChannels(f(r), f(g), f(b), alpha = f(a))
  }

  /** display-p3 0–1 (`P3`) as channels. */
  fun p3(r: Double, g: Double, b: Double, a: Double): ColorChannels = ColorChannels(r, g, b, alpha = a)

  // MARK: color-mix()

  /**
   * `color-mix()` of two colors in `space` (CSS Color 5 §2): `share` is `b`'s, 0–1, and
   * `alphaMultiplier` the multiplier of shares that add up to less than 100%. Premultiplied; hues
   * by `hue`. The result is in `space`.
   */
  fun mix(
    space: ColorSpaceCode,
    hue: HueMethod,
    a: ColorInSpace,
    b: ColorInSpace,
    share: Double,
    alphaMultiplier: Double,
  ): ColorChannels {
    val ca = convert(a.channels, a.space, space)
    val cb = convert(b.channels, b.space, space)
    val cac: MutableList<Double?> = ca.c.toMutableList()
    val cbc: MutableList<Double?> = cb.c.toMutableList()
    var caAlpha = ca.alpha
    var cbAlpha = cb.alpha
    // A missing component takes the other color's (CSS Color 4 §12.2).
    for (i in 0 until 3) {
      val x = cac[i]
      val y = cbc[i]
      if (x == null && y != null) {
        cac[i] = y
      } else if (x != null && y == null) {
        cbc[i] = x
      }
    }
    if (caAlpha == null && cbAlpha != null) {
      caAlpha = cbAlpha
    } else if (caAlpha != null && cbAlpha == null) {
      cbAlpha = caAlpha
    }
    val h = hueIndex(space)
    if (h != null) {
      val x = cac[h]
      val y = cbc[h]
      if (x != null && y != null) {
        val (fx, fy) = fixHues(x, y, hue)
        cac[h] = fx
        cbc[h] = fy
      }
    }
    val aa = caAlpha ?: 0.0
    val ab = cbAlpha ?: 0.0
    val t = share
    val alpha = aa * (1.0 - t) + ab * t
    val out = MutableList<Double?>(3) { null }
    for (i in 0 until 3) {
      val x = cac[i] ?: continue
      val y = cbc[i] ?: continue
      out[i] = if (i == h) {
        remEuclid(x * (1.0 - t) + y * t, 360.0)
      } else if (alpha == 0.0) {
        x * (1.0 - t) + y * t
      } else {
        (x * aa * (1.0 - t) + y * ab * t) / alpha
      }
    }
    return ColorChannels(out, alpha * alphaMultiplier)
  }

  /** Two hues adjusted for interpolation by `method` (CSS Color 4 §12.4). */
  fun fixHues(hueA: Double, hueB: Double, method: HueMethod): kotlin.Pair<Double, Double> {
    val a = remEuclid(hueA, 360.0)
    var b = remEuclid(hueB, 360.0)
    val d = b - a
    when (method) {
      HueMethod.LONGER ->
        if (d >= 0.0 && d < 180.0 && d != 0.0) {
          b -= 360.0
        } else if (d >= -180.0 && d <= 0.0 && d != 0.0) {
          b += 360.0
        }
      HueMethod.INCREASING -> if (d < 0.0) b += 360.0
      HueMethod.DECREASING -> if (d > 0.0) b -= 360.0
      HueMethod.SHORTER ->
        if (d > 180.0) {
          b -= 360.0
        } else if (d < -180.0) {
          b += 360.0
        }
    }
    return kotlin.Pair(a, b)
  }

  // MARK: Relative colors

  /**
   * The space of a relative color's function, the scale from the function's channel to the
   * space's, and the factor of its channels' percentages: `rgb()` 0–255, `hsl()`/`hwb()` 0–100 with
   * the hue in degrees, `lab()` `l` 0–100 and `a`/`b` of ±125, `lch()` `c` of 150, `oklab()` `l`
   * 0–1 and `a`/`b` of ±0.4, `oklch()` `c` of 0.4, `color()` 0–1.
   */
  fun modelSpace(model: ColorModel): ModelSpace = when (model) {
    ColorModel.Rgb -> ModelSpace(
      ColorSpaceCode.SRGB,
      doubleArrayOf(1.0 / 255.0, 1.0 / 255.0, 1.0 / 255.0),
      doubleArrayOf(255.0, 255.0, 255.0),
    )
    ColorModel.Hsl -> ModelSpace(ColorSpaceCode.HSL, doubleArrayOf(1.0, 1.0, 1.0), doubleArrayOf(1.0, 1.0, 1.0))
    ColorModel.Hwb -> ModelSpace(ColorSpaceCode.HWB, doubleArrayOf(1.0, 1.0, 1.0), doubleArrayOf(1.0, 1.0, 1.0))
    ColorModel.Lab -> ModelSpace(ColorSpaceCode.LAB, doubleArrayOf(1.0, 1.0, 1.0), doubleArrayOf(1.0, 1.25, 1.25))
    ColorModel.Lch -> ModelSpace(ColorSpaceCode.LCH, doubleArrayOf(1.0, 1.0, 1.0), doubleArrayOf(1.0, 1.5, 1.0))
    ColorModel.Oklab ->
      ModelSpace(ColorSpaceCode.OKLAB, doubleArrayOf(1.0, 1.0, 1.0), doubleArrayOf(0.01, 0.004, 0.004))
    ColorModel.Oklch ->
      ModelSpace(ColorSpaceCode.OKLCH, doubleArrayOf(1.0, 1.0, 1.0), doubleArrayOf(0.01, 0.004, 1.0))
    is ColorModel.Color -> ModelSpace(model.space, doubleArrayOf(1.0, 1.0, 1.0), doubleArrayOf(0.01, 0.01, 0.01))
  }

  /** How many operands an operation of a channel program takes; `null` for a code that isn't one (2–26). */
  fun arityOfOp(code: Int): Int? = when (code) {
    8 -> 3 // clamp
    9, 10, 11, 16, 17, 18, 19, 20, 21, 22, 23, 24 -> 1
    in 2..26 -> 2
    else -> null
  }

  /**
   * Runs a channel program (CSS Color 5 §4.1) over the origin's channels `env` (the three of the
   * function, then alpha): the channel, or `null` for a program that doesn't end with one finite
   * value (the channel's `none`).
   */
  fun run(program: List<ProgramOp>, env: DoubleArray): Double? {
    val stack = ArrayList<Double>(4)
    for (op in program) {
      when (op) {
        is ProgramOp.Channel -> {
          if (op.index >= env.size) return null
          stack.add(env[op.index])
        }
        is ProgramOp.Number -> stack.add(op.value.toDouble())
        is ProgramOp.Op -> {
          val code = op.code
          val n = arityOfOp(code) ?: return null
          if (stack.size < n) return null
          val args = DoubleArray(n) { stack[stack.size - n + it] }
          repeat(n) { stack.removeAt(stack.size - 1) }
          val v: Double = when (code) {
            2 -> args[0] + args[1]
            3 -> args[0] - args[1]
            4 -> args[0] * args[1]
            5 -> args[0] / args[1]
            6 -> fmin(args[0], args[1])
            7 -> fmax(args[0], args[1])
            8 -> fmin(fmax(args[1], args[0]), args[2]) // clamp(lo, v, hi)
            9 -> abs(args[0])
            10 -> if (args[0] == 0.0) 0.0 else signum(args[0])
            11 -> -args[0]
            12 -> roundHalfAway(args[0] / args[1]) * args[1]
            // CSS's `mod()` takes the sign of the divisor.
            13 -> args[0] - args[1] * floor(args[0] / args[1])
            14 -> args[0] % args[1]
            15 -> args[0].pow(args[1])
            16 -> sqrt(args[0])
            17 -> exp(args[0])
            18 -> ln(args[0])
            19 -> sin(toRadians(args[0]))
            20 -> cos(toRadians(args[0]))
            21 -> tan(toRadians(args[0]))
            22 -> toDegrees(asin(args[0]))
            23 -> toDegrees(acos(args[0]))
            24 -> toDegrees(atan(args[0]))
            25 -> toDegrees(atan2(args[0], args[1]))
            26 -> hypot(args[0], args[1])
            else -> return null
          }
          stack.add(v)
        }
      }
    }
    if (stack.size != 1 || !stack[0].isFinite()) return null
    return stack[0]
  }

  /**
   * A relative color (CSS Color 5 §4): the origin in the function's space, each of the four
   * programs (the model's three channels, then alpha) run over its channels as the function writes
   * them; the result in that space. A program that gives no value is 0.
   */
  fun relative(model: ColorModel, origin: ColorInSpace, programs: List<List<ProgramOp>>): ColorInSpace {
    val (space, scale, _) = modelSpace(model)
    val o = convert(origin.channels, origin.space, space)
    val v = o.values
    val env = doubleArrayOf(v[0] / scale[0], v[1] / scale[1], v[2] / scale[2], o.alphaValue)
    fun channel(i: Int): Double = (if (i < programs.size) run(programs[i], env) else null) ?: 0.0
    val out = DoubleArray(3) { channel(it) * scale[it] }
    val alpha = clamp(channel(3), 0.0, 1.0)
    return ColorInSpace(space, ColorChannels(out[0], out[1], out[2], alpha = alpha))
  }

  /** `relative` for a model's wire code: `null` for a model this version doesn't know. */
  fun relative(modelCode: Int, origin: ColorInSpace, programs: List<List<ProgramOp>>): ColorInSpace? {
    val model = ColorModel.fromCode(modelCode) ?: return null
    return relative(model, origin, programs)
  }
}
