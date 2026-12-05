package com.margelo.nitro.css.paint

import kotlin.math.abs
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/** The color roles as Material 3 colors (MaterialRoles.kt): the table, the sources, the tone interpolation. */
class MaterialRolesTests {
  /** The roles of crates/css-schema/src/style.rs `ColorRole`, by code. */
  private val names =
    listOf(
      "label", "secondary-label", "tertiary-label", "quaternary-label", "placeholder", "link", "accent", "separator",
      "background", "secondary-background", "tertiary-background", "grouped-background", "secondary-grouped-background",
      "fill", "secondary-fill", "system-red", "system-orange", "system-yellow", "system-green", "system-teal",
      "system-blue", "system-indigo", "system-purple", "system-pink", "system-gray", "on-accent",
    )

  @Test
  fun everyRoleHasAnEntry() {
    assertEquals(names.size, MaterialRoles.ROLES.size)
    assertEquals(names.size, MaterialRoles.colors(MaterialRoles.Baseline, false).size)
  }

  @Test
  fun baselineIsMaterialsBaselineScheme() {
    // Compose Material 3's ColorLightTokens / ColorDarkTokens (androidx-main, v0_210).
    val light = MaterialRoles.colors(MaterialRoles.Baseline, false)
    val dark = MaterialRoles.colors(MaterialRoles.Baseline, true)
    fun at(name: String) = names.indexOf(name)
    assertEquals(0xFF1D1B20.toInt(), light[at("label")])
    assertEquals(0xFFE6E0E9.toInt(), dark[at("label")])
    assertEquals(0xFF6750A4.toInt(), light[at("accent")])
    assertEquals(0xFFD0BCFF.toInt(), dark[at("accent")])
    assertEquals(0xFFFFFFFF.toInt(), light[at("on-accent")])
    assertEquals(0xFF381E72.toInt(), dark[at("on-accent")])
    assertEquals(0xFFFEF7FF.toInt(), light[at("background")])
    assertEquals(0xFF141218.toInt(), dark[at("background")])
    assertEquals(0xFFB3261E.toInt(), light[at("system-red")])
    assertEquals(0xFF79747E.toInt(), light[at("system-gray")])
    // Material's disabled-content opacity: onSurface at 38 %.
    assertEquals((0x61 shl 24) or 0x1D1B20, light[at("tertiary-label")])
    // A hue keeps its hue: system-blue is iOS's blue whatever the source.
    assertEquals(0xFF007AFF.toInt(), light[at("system-blue")])
  }

  /** A device's palettes made of exact CIELAB tones (L* = tone, a fixed hue and chroma per palette). */
  private class Synthetic(private val roles: Boolean) : MaterialRoles.Source {
    var asked = 0

    override fun role(m3: MaterialRoles.M3, dark: Boolean): Int? =
      if (roles) 0xFF000000.toInt() or (m3.ordinal * 0x010101) else null

    override fun step(palette: MaterialRoles.Palette, step: Int): Int? {
      if (palette == MaterialRoles.Palette.ERROR) return null
      asked++
      val tone = MaterialRoles.STEPS.first { it.second == step }.first
      val (a, b) = when (palette) {
        MaterialRoles.Palette.PRIMARY -> 30.0 to -40.0
        MaterialRoles.Palette.NEUTRAL -> 2.0 to -3.0
        else -> 4.0 to -6.0
      }
      return MaterialRoles.Lab.toArgb(doubleArrayOf(tone.toDouble(), a, b))
    }
  }

  @Test
  fun theSystemsOwnRolesComeFirst() {
    val c = MaterialRoles.colors(Synthetic(roles = true), false)
    assertEquals(0xFF000000.toInt() or (MaterialRoles.M3.ON_SURFACE.ordinal * 0x010101), c[names.indexOf("label")])
  }

  @Test
  fun aToneBetweenStepsIsInterpolatedInCieLab() {
    val source = Synthetic(roles = false)
    for (tone in listOf(98, 96, 94, 92, 24, 22, 17, 12, 6, 4)) {
      val c = MaterialRoles.tone(source, MaterialRoles.Palette.NEUTRAL, tone)!!
      val l = MaterialRoles.Lab.of(c)[0]
      assertTrue(abs(l - tone) < 0.6, "tone $tone has L* $l")
    }
    // At a step, the step itself.
    assertEquals(source.step(MaterialRoles.Palette.PRIMARY, 600), MaterialRoles.tone(source, MaterialRoles.Palette.PRIMARY, 40))
    // No palette (error before Android 14): the baseline.
    val light = MaterialRoles.colors(source, false)
    assertEquals(0xFFB3261E.toInt(), light[names.indexOf("system-red")])
  }

  @Test
  fun labRoundTrips() {
    for (c in listOf(0xFF000000.toInt(), 0xFFFFFFFF.toInt(), 0xFF6750A4.toInt(), 0xFFFEF7FF.toInt(), 0xFF141218.toInt(), 0xFF007AFF.toInt())) {
      assertEquals(c, MaterialRoles.Lab.toArgb(MaterialRoles.Lab.of(c)), Integer.toHexString(c))
    }
    assertTrue(MaterialRoles.Lab.deltaE(0xFF000000.toInt(), 0xFFFFFFFF.toInt()) > 99.0)
  }
}
