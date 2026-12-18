// Platform-independent planning, downscale metrics, cache keys and opaque-barrier predicates for `filter: drop-shadow()`
// (paint/DropShadowPlan.kt).

package com.nucss.paint
import kotlin.math.abs
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotEquals
import kotlin.test.assertTrue

class DropShadowPlanTests {
  @Test
  fun downscaleFactorFollowsSigmaThresholds() {
    assertEquals(1, DropShadowPlan.downscaleFactor(0f))
    assertEquals(1, DropShadowPlan.downscaleFactor(3.9f))
    assertEquals(2, DropShadowPlan.downscaleFactor(4.0f))
    assertEquals(2, DropShadowPlan.downscaleFactor(11.9f))
    assertEquals(4, DropShadowPlan.downscaleFactor(12.0f))
    assertEquals(4, DropShadowPlan.downscaleFactor(22.5f))
  }

  @Test
  fun metricsComputeScaledRadiusPaddingAndBudget() {
    // Boarding pass: 990 x 1588 px, blur 16dp @ 2.8125 density -> sigma = 22.5 px -> k = 4.
    val m = DropShadowPlan.Metrics.of(990, 1588, 22.5f)
    assertEquals(4, m.downscale)
    assertTrue(abs(m.sigmaDown - 5.625f) < 1e-4f)
    val expectedRadius = ((5.625f - 0.5f) / 0.57735f).coerceAtLeast(0f)
    assertTrue(abs(m.radiusDown - expectedRadius) < 1e-4f)
    // padDown = ceil(4 * 5.625) + 2 = 25
    assertEquals(25, m.padDown)
    assertEquals(248, m.scaledWidth)
    assertEquals(397, m.scaledHeight)
    assertEquals(298, m.bitmapWidth)
    assertEquals(447, m.bitmapHeight)
    assertTrue(m.bytes < 150_000L, "expected ~133 KB ALPHA_8 bitmap, got ${m.bytes}")
    assertTrue(m.fitsCache)

    // Huge sharp shadow (k = 1, 2500 x 2500) exceeds 4 MB ALPHA_8 budget.
    val huge = DropShadowPlan.Metrics.of(2500, 2500, 2f)
    assertEquals(1, huge.downscale)
    assertTrue(huge.bytes > DROP_SHADOW_CACHE_BYTES)
    assertFalse(huge.fitsCache)
  }

  @Test
  fun dropShadowKeyIsIndependentOfColorAndOffsetAndSharesAcrossIdenticalCards() {
    val part = SilhouettePart(
      left = 0,
      top = 0,
      width = 990,
      height = 1588,
      density = 2.8125f,
      radii = List(4) { CornerRadius(22.0) },
      continuous = false,
      maskKey = null,
    )
    val a = DropShadowKey.of(990, 1588, 22.5f, 4, listOf(part))
    val b = DropShadowKey.of(990, 1588, 22.5f, 4, listOf(part.copy()))
    assertEquals(a, b)
    assertEquals(a.hashCode(), b.hashCode())

    // Changing blur, size, radii or mask invalidates the key.
    assertNotEquals(a, DropShadowKey.of(990, 1588, 16.0f, 4, listOf(part)))
    assertNotEquals(a, DropShadowKey.of(991, 1588, 22.5f, 4, listOf(part)))
    assertNotEquals(a, DropShadowKey.of(990, 1588, 22.5f, 4, listOf(part.copy(radii = List(4) { CornerRadius(12.0) }))))
    val mask = MaskBitmapKey.of(
      990, 1588, 2.8125f, List(4) { 0.0 }, List(4) { CornerRadius(22.0) }, false,
      emptyList(), emptyList(), emptyList(),
    )
    assertNotEquals(a, DropShadowKey.of(990, 1588, 22.5f, 4, listOf(part.copy(maskKey = mask))))
  }

  @Test
  fun opaqueClippedBarrierPredicateIsConservative() {
    val valid = BarrierProps(
      visible = true,
      concealed = false,
      opaqueAlpha = true,
      clipsContent = true,
      opaqueBackground = true,
      hasOuterShadow = false,
      hasOutline = false,
    )
    assertTrue(valid.isOpaqueClippedBarrier)
    assertFalse(valid.copy(visible = false).isOpaqueClippedBarrier)
    assertFalse(valid.copy(concealed = true).isOpaqueClippedBarrier)
    assertFalse(valid.copy(opaqueAlpha = false).isOpaqueClippedBarrier)
    assertFalse(valid.copy(clipsContent = false).isOpaqueClippedBarrier)
    assertFalse(valid.copy(opaqueBackground = false).isOpaqueClippedBarrier)
    assertFalse(valid.copy(hasOuterShadow = true).isOpaqueClippedBarrier)
    assertFalse(valid.copy(hasOutline = true).isOpaqueClippedBarrier)
  }

  @Test
  fun platformBackgroundEmptyPredicateAcceptsEmptyNitroUiGradientDrawable() {
    assertTrue(PlatformBackgroundProps(isNull = true).isEmpty)
    assertTrue(PlatformBackgroundProps(isTransparentColor = true).isEmpty)
    assertFalse(PlatformBackgroundProps().isEmpty)

    // NitroUI ViewState.bind always installs a colourless, strokeless GradientDrawable.
    val nitroEmpty = PlatformBackgroundProps(
      isGradientDrawable = true,
      hasGradientColors = false,
      hasVisibleFillColor = false,
      hasHostViewState = true,
      hasVisibleStroke = false,
    )
    assertTrue(nitroEmpty.isEmpty)
    assertFalse(nitroEmpty.copy(hasHostViewState = false).isEmpty)
    assertFalse(nitroEmpty.copy(hasGradientColors = true).isEmpty)
    assertFalse(nitroEmpty.copy(hasVisibleFillColor = true).isEmpty)
    assertFalse(nitroEmpty.copy(hasVisibleStroke = true).isEmpty)
  }

  @Test
  fun shouldBakeAnalyticalBypassesWarmUpGateWhenDynamicFallbackUnavailable() {
    assertFalse(DropShadowPlan.shouldBakeAnalytical(gateReady = false, sdkInt = 34, hardwareAccelerated = true))
    assertTrue(DropShadowPlan.shouldBakeAnalytical(gateReady = true, sdkInt = 34, hardwareAccelerated = true))
    assertTrue(DropShadowPlan.shouldBakeAnalytical(gateReady = false, sdkInt = 30, hardwareAccelerated = true))
    assertTrue(DropShadowPlan.shouldBakeAnalytical(gateReady = false, sdkInt = 26, hardwareAccelerated = true))
    assertTrue(DropShadowPlan.shouldBakeAnalytical(gateReady = false, sdkInt = 34, hardwareAccelerated = false))
  }

  @Test
  fun willNotDrawTransitionClearsOnActiveAndAlwaysRestoresOwnedFlagOnDisable() {
    // Wrapper ViewGroup with no background/foreground starts with WILL_NOT_DRAW = true.
    val enable = DropShadowPlan.willNotDrawTransition(
      active = true,
      hostWillNotDraw = true,
      wasCleared = false,
    )
    assertTrue(enable.clearFlag)
    assertFalse(enable.restoreFlag)
    assertTrue(enable.nextCleared)

    // Re-configuring while already active and already cleared is a no-op that preserves ownership.
    val steady = DropShadowPlan.willNotDrawTransition(
      active = true,
      hostWillNotDraw = false,
      wasCleared = enable.nextCleared,
    )
    assertFalse(steady.clearFlag)
    assertFalse(steady.restoreFlag)
    assertTrue(steady.nextCleared)

    // Disabling always restores WILL_NOT_DRAW whenever this drawer cleared it (View.setFlags keeps
    // PFLAG_SKIP_DRAW cleared while a background/foreground drawable exists, and re-enables draw
    // skipping once drawables are removed on recycle).
    val disableOwned = DropShadowPlan.willNotDrawTransition(
      active = false,
      hostWillNotDraw = false,
      wasCleared = steady.nextCleared,
    )
    assertFalse(disableOwned.clearFlag)
    assertTrue(disableOwned.restoreFlag)
    assertFalse(disableOwned.nextCleared)

    // Repeated disable after restore is a no-op.
    val disableAgain = DropShadowPlan.willNotDrawTransition(
      active = false,
      hostWillNotDraw = true,
      wasCleared = disableOwned.nextCleared,
    )
    assertFalse(disableAgain.clearFlag)
    assertFalse(disableAgain.restoreFlag)
    assertFalse(disableAgain.nextCleared)

    // Host that already had WILL_NOT_DRAW = false before shadow was enabled is never flipped to true.
    val neverOwned = DropShadowPlan.willNotDrawTransition(
      active = true,
      hostWillNotDraw = false,
      wasCleared = false,
    )
    assertFalse(neverOwned.clearFlag)
    assertFalse(neverOwned.nextCleared)
    val disableNeverOwned = DropShadowPlan.willNotDrawTransition(
      active = false,
      hostWillNotDraw = false,
      wasCleared = neverOwned.nextCleared,
    )
    assertFalse(disableNeverOwned.restoreFlag)
  }
}
