// The color math against `color-vectors.json`: the numbers the core's
// `css_compiler::color` computes (written by crates/css-compiler/tests/color_vectors.rs), which the
// host's `Mix` and `From` must reproduce.
//
// The same tests as ios/Paint/Tests/ColorMathTests.swift.

package com.margelo.nitro.css.paint

import java.io.File
import kotlin.math.abs
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

private const val TOLERANCE = 1e-4

private val colorVectors: Map<String, Any?> by lazy {
  val file = File(colorVectorsDir, "color-vectors.json")
  @Suppress("UNCHECKED_CAST")
  (Json.parse(file.readText(Charsets.UTF_8)) as? Map<String, Any?>) ?: error("can't read ${file.path}")
}

/** The entries of one array of the file (`convert`, `wire`, `mix`, `relative`). */
@Suppress("UNCHECKED_CAST")
private fun entries(key: String): List<Map<String, Any?>> =
  (colorVectors[key] as? List<Any?>)?.mapNotNull { it as? Map<String, Any?> } ?: emptyList()

private val spaceNames: Map<String, ColorSpaceCode> = mapOf(
  "srgb" to ColorSpaceCode.SRGB, "srgb-linear" to ColorSpaceCode.SRGB_LINEAR, "oklab" to ColorSpaceCode.OKLAB,
  "oklch" to ColorSpaceCode.OKLCH, "lab" to ColorSpaceCode.LAB, "lch" to ColorSpaceCode.LCH,
  "hsl" to ColorSpaceCode.HSL, "hwb" to ColorSpaceCode.HWB, "xyz-d65" to ColorSpaceCode.XYZ_D65,
  "xyz-d50" to ColorSpaceCode.XYZ_D50, "display-p3" to ColorSpaceCode.DISPLAY_P3,
  "a98-rgb" to ColorSpaceCode.A98_RGB, "prophoto-rgb" to ColorSpaceCode.PROPHOTO_RGB,
  "rec2020" to ColorSpaceCode.REC2020,
)

private val hueNames: Map<String, HueMethod> = mapOf(
  "shorter" to HueMethod.SHORTER, "longer" to HueMethod.LONGER, "increasing" to HueMethod.INCREASING,
  "decreasing" to HueMethod.DECREASING,
)

private val opNames: List<String> = listOf(
  "+", "-", "*", "/", "min", "max", "clamp", "abs", "sign", "neg", "round", "mod", "rem", "pow",
  "sqrt", "exp", "log", "sin", "cos", "tan", "asin", "acos", "atan", "atan2", "hypot",
)

private fun space(v: Any?): ColorSpaceCode = (v as? String)?.let { spaceNames[it] } ?: error("space $v")

private fun numbers(v: Any?): List<Double> = ((v as? List<*>) ?: emptyList<Any?>()).map { (it as? Double) ?: Double.NaN }

private fun optionals(v: Any?): List<Double?> = ((v as? List<*>) ?: emptyList<Any?>()).map { it as? Double }

/** `{"space", "c", "alpha"}`. */
private fun color(v: Any?): ColorInSpace {
  @Suppress("UNCHECKED_CAST")
  val o = (v as? Map<String, Any?>) ?: emptyMap()
  return ColorInSpace(space(o["space"]), ColorChannels(optionals(o["c"]), o["alpha"] as? Double))
}

private fun model(name: String): ColorModel = when (name) {
  "rgb" -> ColorModel.Rgb
  "hsl" -> ColorModel.Hsl
  "hwb" -> ColorModel.Hwb
  "lab" -> ColorModel.Lab
  "lch" -> ColorModel.Lch
  "oklab" -> ColorModel.Oklab
  "oklch" -> ColorModel.Oklch
  else -> {
    if (!(name.startsWith("color(") && name.endsWith(")"))) error("model $name")
    ColorModel.Color(space(name.drop(6).dropLast(1)))
  }
}

/** `["c0", 0.5, "*"]`: channels, numbers (written from the `f32`), operations by CSS name. */
private fun program(v: Any?): List<ProgramOp> = ((v as? List<*>) ?: emptyList<Any?>()).map { item ->
  if (item is String) {
    val i = if (item.startsWith("c")) item.drop(1).toIntOrNull()?.takeIf { it in 0..255 } else null
    if (i != null) return@map ProgramOp.Channel(i)
    val opIndex = opNames.indexOf(item)
    if (opIndex < 0) error("op $item")
    return@map ProgramOp.Op(2 + opIndex)
  }
  ProgramOp.Number(((item as? Double) ?: Double.NaN).toFloat())
}

private fun close(a: List<Double?>, b: List<Double?>): Boolean =
  a.size == b.size && a.zip(b).all { (x, y) ->
    when {
      x == null && y == null -> true
      x != null && y != null -> abs(x - y) < TOLERANCE
      else -> false
    }
  }

class ColorMathTests {
  @Test
  fun theVectorsAreThere() = expecting {
    that(entries("convert").size == 42) { "convert: ${entries("convert").size}" }
    that(entries("wire").isNotEmpty() && entries("mix").isNotEmpty() && entries("relative").isNotEmpty()) { "empty" }
  }

  @Test
  fun conversionsMatchTheCore() = expecting {
    for (e in entries("convert")) {
      val from = space(e["from"])
      val to = space(e["to"])
      val input = numbers(e["in"])
      val out = ColorMath.convert(ColorChannels(input[0], input[1], input[2], alpha = 1.0), from, to)
      that(close(out.c, optionals(e["out"]))) { "$from → $to of $input: ${out.c}" }
    }
  }

  @Test
  fun wireFormsMatchTheCore() = expecting {
    for (e in entries("wire")) {
      val s = space(e["space"])
      val i = numbers(e["in"])
      val w = ColorMath.toWire(s, ColorChannels(i[0], i[1], i[2], alpha = i[3]))
      val rgba = e["rgba"] as? List<*>
      if (rgba != null) {
        // NSNumber.uint8Value of the JSON's integers.
        val want = rgba.map { ((it as Double).toLong() and 0xFF).toInt() }
        that(w == ColorWire.Rgba(want[0], want[1], want[2], want[3])) { "$s $i: $w" }
      } else {
        val want = numbers(e["p3"])
        if (w !is ColorWire.P3) {
          issue("$s $i: $w, want p3 $want")
          continue
        }
        that(close(listOf(w.r, w.g, w.b, w.a), want)) { "$s $i: $w, want p3 $want" }
      }
    }
  }

  @Test
  fun mixesMatchTheCore() = expecting {
    for (e in entries("mix")) {
      val s = space(e["space"])
      val hue = hueNames[(e["hue"] as? String) ?: ""] ?: error("hue")
      val out = ColorMath.mix(
        space = s, hue = hue, a = color(e["a"]), b = color(e["b"]),
        share = (e["share"] as? Double) ?: Double.NaN,
        alphaMultiplier = (e["alpha"] as? Double) ?: Double.NaN,
      )
      val want = color(e["out"])
      that(want.space == s) { "space ${want.space} != $s" }
      that(close(out.c + out.alpha, want.channels.c + want.channels.alpha)) {
        "mix in $s $hue: $out, want ${want.channels}"
      }
    }
  }

  @Test
  fun relativeColorsMatchTheCore() = expecting {
    for (e in entries("relative")) {
      val m = model((e["model"] as? String) ?: "")
      val programs = ((e["programs"] as? List<*>) ?: emptyList<Any?>()).map(::program)
      val out = ColorMath.relative(m, color(e["origin"]), programs)
      val want = color(e["out"])
      that(out.space == want.space) { "$m" }
      that(close(out.channels.c + out.channels.alpha, want.channels.c + want.channels.alpha)) {
        "$m: ${out.channels}, want ${want.channels}"
      }
      that(ColorMath.relative(m.code, color(e["origin"]), programs)?.space == want.space) { "$m by code" }
    }
  }

  @Test
  fun programsEndWithOneFiniteValue() {
    val env = doubleArrayOf(1.0, 2.0, 3.0, 0.5)
    fun n(v: Float) = ProgramOp.Number(v)
    fun op(c: Int) = ProgramOp.Op(c)
    fun ch(i: Int) = ProgramOp.Channel(i)
    assertEquals(1.0, ColorMath.run(listOf(ch(3), n(2f), op(4)), env))
    assertNull(ColorMath.run(listOf(n(1f), n(2f)), env), "two values")
    assertNull(ColorMath.run(listOf(op(2)), env), "operands missing")
    assertNull(ColorMath.run(listOf(n(1f), n(0f), op(5)), env), "not finite")
    assertNull(ColorMath.run(listOf(ch(4)), env), "no such channel")
    assertNull(ColorMath.run(listOf(n(1f), op(27)), env), "unknown operation")
    assertEquals(2.0, ColorMath.run(listOf(n(-7f), n(3f), op(13)), env), "mod takes the divisor's sign")
    assertEquals(-1.0, ColorMath.run(listOf(n(-7f), n(3f), op(14)), env))
    assertEquals(3.0, ColorMath.run(listOf(n(0f), n(5f), n(3f), op(8)), env))
    assertEquals(3.0, ColorMath.run(listOf(n(2.5f), n(1f), op(12)), env), "half away from zero")
    // A program that gives nothing is the channel's `none`, 0.
    val r = ColorMath.relative(
      ColorModel.Rgb, ColorInSpace(ColorSpaceCode.SRGB, ColorMath.srgb8(255, 0, 0, 255)),
      listOf(listOf(ch(0)), emptyList(), listOf(n(1f), n(1f)), listOf(ch(3))),
    )
    assertEquals(ColorChannels(1.0, 0.0, 0.0, alpha = 1.0), r.channels)
    assertNull(ColorMath.relative(9, ColorInSpace(ColorSpaceCode.SRGB, ColorMath.srgb8(0, 0, 0, 255)), emptyList()))
  }

  @Test
  fun hueMethods() {
    assertEquals(Pair(10.0, -10.0), ColorMath.fixHues(10.0, 350.0, HueMethod.SHORTER))
    assertEquals(Pair(10.0, 350.0), ColorMath.fixHues(10.0, 350.0, HueMethod.LONGER))
    assertEquals(Pair(350.0, 370.0), ColorMath.fixHues(350.0, 10.0, HueMethod.INCREASING))
    assertEquals(Pair(10.0, -10.0), ColorMath.fixHues(10.0, 350.0, HueMethod.DECREASING))
    val gray = ColorMath.convert(ColorMath.srgb8(128, 128, 128, 255), ColorSpaceCode.SRGB, ColorSpaceCode.OKLCH)
    assertNull(gray.c[2], "an achromatic color's hue is missing")
    assertTrue(HueMethod.fromWire(9) == HueMethod.SHORTER && ColorSpaceCode.fromWire(99) == ColorSpaceCode.XYZ_D65)
  }
}
