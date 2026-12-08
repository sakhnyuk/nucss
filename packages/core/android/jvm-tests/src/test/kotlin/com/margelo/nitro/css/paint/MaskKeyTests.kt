// Platform-independent cache key tests for `mask-image` ALPHA_8 caching (paint/MaskKey.kt):
// - identical masks share one key (e.g. stacked tickets, repeated icons),
// - any change in size, density, clip box/radii, mode, composite, resolved colors or image generation changes the key,
// - pending async images (`generation < 0`) are not cacheable,
// - masks exceeding `MASK_BITMAP_BYTES` (4 MB) are rejected for direct fallback.

package com.margelo.nitro.css.paint

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotEquals
import kotlin.test.assertTrue

class MaskKeyTests {
  private fun srgb(r: Int, g: Int, b: Int, a: Int = 255) =
    ColorInSpace(ColorSpaceCode.SRGB, ColorMath.srgb8(r, g, b, a))

  private val black = srgb(0, 0, 0, 255)
  private val clear = srgb(0, 0, 0, 0)
  private val white = srgb(255, 255, 255, 255)

  private fun notchLayer(cx: Float, composite: CssMaskComposite = CssMaskComposite.ADD, mode: CssMaskMode = CssMaskMode.ALPHA) =
    Layer(
      image = LayerImage.Radial(cx, 400f, 12.5f, 12.5f),
      tile = Frame(0f, 0f, 350f, 560f),
      clip = CssLayerClip.BORDER_BOX.code,
      mode = mode.code,
      composite = composite.code,
    )

  @Test
  fun identicalMasksShareOneKey() {
    val layers = listOf(notchLayer(0f), notchLayer(350f, CssMaskComposite.INTERSECT))
    val stops = listOf(
      listOf(GradientRamp.Stop(0.0, clear), GradientRamp.Stop(1.0, black)),
      listOf(GradientRamp.Stop(0.0, clear), GradientRamp.Stop(1.0, black)),
    )
    val a = MaskBitmapKey.of(990, 1588, 2.8125f, List(4) { 0.0 }, List(4) { CornerRadius(22.0) }, false, layers, stops, emptyList())
    val b = MaskBitmapKey.of(990, 1588, 2.8125f, List(4) { 0.0 }, List(4) { CornerRadius(22.0) }, false, layers, stops, emptyList())
    assertEquals(a, b)
    assertEquals(a.hashCode(), b.hashCode())
    assertTrue(a.fitsCache)
    assertTrue(a.cacheable)
    assertEquals(990L * 1588L, a.bytes)
  }

  @Test
  fun borderBoxZeroRadiiNormalizesBorderWidthsForSharing() {
    val iconLayer = Layer(LayerImage.Image(0L), tile = Frame(0f, 0f, 24f, 24f), clip = CssLayerClip.BORDER_BOX.code)
    val a = MaskBitmapKey.of(64, 64, 2.0f, listOf(0.0, 0.0, 0.0, 0.0), List(4) { CornerRadius.ZERO }, false, listOf(iconLayer), listOf(emptyList()), listOf(1))
    val b = MaskBitmapKey.of(64, 64, 2.0f, listOf(2.0, 2.0, 2.0, 2.0), List(4) { CornerRadius.ZERO }, true, listOf(iconLayer), listOf(emptyList()), listOf(1))
    assertEquals(a, b)
  }

  @Test
  fun changingAnyVisualParameterInvalidatesKey() {
    val layers = listOf(notchLayer(0f), notchLayer(350f, CssMaskComposite.INTERSECT))
    val stops = listOf(
      listOf(GradientRamp.Stop(0.0, clear), GradientRamp.Stop(1.0, black)),
      listOf(GradientRamp.Stop(0.0, clear), GradientRamp.Stop(1.0, black)),
    )
    val base = MaskBitmapKey.of(990, 1588, 2.8125f, List(4) { 0.0 }, List(4) { CornerRadius(22.0) }, false, layers, stops, emptyList())

    // Size, density, radii
    assertNotEquals(base, MaskBitmapKey.of(991, 1588, 2.8125f, List(4) { 0.0 }, List(4) { CornerRadius(22.0) }, false, layers, stops, emptyList()))
    assertNotEquals(base, MaskBitmapKey.of(990, 1588, 3.0f, List(4) { 0.0 }, List(4) { CornerRadius(22.0) }, false, layers, stops, emptyList()))
    assertNotEquals(base, MaskBitmapKey.of(990, 1588, 2.8125f, List(4) { 0.0 }, List(4) { CornerRadius(16.0) }, false, layers, stops, emptyList()))

    // Composite and mode
    val subtractLayers = listOf(notchLayer(0f), notchLayer(350f, CssMaskComposite.SUBTRACT))
    assertNotEquals(base, MaskBitmapKey.of(990, 1588, 2.8125f, List(4) { 0.0 }, List(4) { CornerRadius(22.0) }, false, subtractLayers, stops, emptyList()))
    val lumLayers = listOf(notchLayer(0f, mode = CssMaskMode.LUMINANCE), notchLayer(350f, CssMaskComposite.INTERSECT))
    assertNotEquals(base, MaskBitmapKey.of(990, 1588, 2.8125f, List(4) { 0.0 }, List(4) { CornerRadius(22.0) }, false, lumLayers, stops, emptyList()))

    // Resolved color change (e.g. light-dark() switch)
    val altStops = listOf(
      listOf(GradientRamp.Stop(0.0, clear), GradientRamp.Stop(1.0, white)),
      listOf(GradientRamp.Stop(0.0, clear), GradientRamp.Stop(1.0, black)),
    )
    assertNotEquals(base, MaskBitmapKey.of(990, 1588, 2.8125f, List(4) { 0.0 }, List(4) { CornerRadius(22.0) }, false, layers, altStops, emptyList()))
  }

  @Test
  fun pendingImagesAreNotCacheableAndGenerationBumpInvalidatesKey() {
    val iconLayer = Layer(LayerImage.Image(0L), tile = Frame(0f, 0f, 64f, 64f))
    val pending = MaskBitmapKey.of(128, 128, 2.0f, List(4) { 0.0 }, List(4) { CornerRadius.ZERO }, false, listOf(iconLayer), listOf(emptyList()), listOf(-1))
    assertTrue(pending.fitsCache)
    assertFalse(pending.cacheable)

    val loaded1 = MaskBitmapKey.of(128, 128, 2.0f, List(4) { 0.0 }, List(4) { CornerRadius.ZERO }, false, listOf(iconLayer), listOf(emptyList()), listOf(1))
    val loaded2 = MaskBitmapKey.of(128, 128, 2.0f, List(4) { 0.0 }, List(4) { CornerRadius.ZERO }, false, listOf(iconLayer), listOf(emptyList()), listOf(2))
    assertTrue(loaded1.cacheable)
    assertNotEquals(loaded1, loaded2)
  }

  @Test
  fun hardwareBitmapMaskIsNotCacheable() {
    val iconLayer = Layer(LayerImage.Image(0L), tile = Frame(0f, 0f, 64f, 64f))
    val hw = MaskBitmapKey.of(
      128, 128, 2.0f, List(4) { 0.0 }, List(4) { CornerRadius.ZERO }, false,
      listOf(iconLayer), listOf(emptyList()), listOf(1), hasHardwareImage = true,
    )
    assertTrue(hw.fitsCache)
    assertFalse(hw.cacheable)
  }

  @Test
  fun maskLargerThanBudgetIsRejectedForDirectFallback() {
    val layer = notchLayer(0f)
    val stops = listOf(listOf(GradientRamp.Stop(0.0, clear), GradientRamp.Stop(1.0, black)))
    val huge = MaskBitmapKey.of(2500, 2500, 2.0f, List(4) { 0.0 }, List(4) { CornerRadius.ZERO }, false, listOf(layer), stops, emptyList())
    assertTrue(huge.bytes > MASK_BITMAP_BYTES)
    assertFalse(huge.fitsCache)
    assertFalse(huge.cacheable)
  }
}
