package com.nucss.rn

import com.nucss.paint.CssBlendMode
import com.nucss.paint.CssFilterOp
import com.nucss.paint.CssHitTarget
import com.nucss.paint.CssLineStyle
import com.nucss.paint.CssOverflow
import com.nucss.paint.CssTransform3Op
import com.nucss.paint.Filter
import com.nucss.paint.InlineCascade
import com.nucss.paint.SID
import com.nucss.paint.Shadow
import com.nucss.paint.StyleRecord
import com.nucss.paint.StyleValue
import com.nucss.paint.Transform3Function
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CssInlinePropsTests {
  @Test
  fun effectiveHitModeCombinesRnPointerEventsAndCssHitBits() {
    // No CSS hit restriction preserves RN pointerEvents verbatim.
    for (mode in InlineHitMode.entries) {
      assertEquals(mode, resolveEffectiveHitMode(mode, 0))
    }

    // NOT_SUBTREE always yields NONE regardless of RN pointerEvents.
    for (mode in InlineHitMode.entries) {
      assertEquals(InlineHitMode.NONE, resolveEffectiveHitMode(mode, CssHitTarget.NOT_SUBTREE))
      assertEquals(
        InlineHitMode.NONE,
        resolveEffectiveHitMode(mode, CssHitTarget.NOT_SELF or CssHitTarget.NOT_SUBTREE),
      )
    }

    // NOT_SELF demotes AUTO/BOX_NONE to BOX_NONE, and BOX_ONLY/NONE to NONE.
    assertEquals(InlineHitMode.BOX_NONE, resolveEffectiveHitMode(InlineHitMode.AUTO, CssHitTarget.NOT_SELF))
    assertEquals(InlineHitMode.BOX_NONE, resolveEffectiveHitMode(InlineHitMode.BOX_NONE, CssHitTarget.NOT_SELF))
    assertEquals(InlineHitMode.NONE, resolveEffectiveHitMode(InlineHitMode.BOX_ONLY, CssHitTarget.NOT_SELF))
    assertEquals(InlineHitMode.NONE, resolveEffectiveHitMode(InlineHitMode.NONE, CssHitTarget.NOT_SELF))
  }

  @Test
  fun explicitTransparentBackgroundAndBorderColorOverrideCss() {
    val state = CssInlinePropsState()
    state.backgroundColorSet = true
    state.backgroundColorArgb = 0 // explicit 'transparent'
    state.borderColors[CssInlinePropsState.EDGE_ALL] = 0 // explicit 'transparent'

    val snap = state.buildSnapshot(100f, 50f, isRtl = false)
    assertFalse(snap.hasBoundsDependentInline)
    assertEquals(StyleValue.Rgba(0, 0, 0, 0), snap.records[SID.BACKGROUND_COLOR])
    for (i in 0 until 4) {
      assertEquals(StyleValue.Rgba(0, 0, 0, 0), snap.records[SID.BORDER_COLOR.first + i])
    }

    // Unset backgroundColor produces no record.
    state.backgroundColorSet = false
    val snap2 = state.buildSnapshot(100f, 50f, isRtl = false)
    assertNull(snap2.records[SID.BACKGROUND_COLOR])
  }

  @Test
  fun rtlBorderWidthsAndPercentRadiiResolveAndFlagBoundsDependence() {
    val state = CssInlinePropsState()
    state.borderWidths[CssInlinePropsState.EDGE_ALL] = 1f
    state.borderWidths[CssInlinePropsState.EDGE_START] = 4f
    state.borderWidths[CssInlinePropsState.EDGE_END] = 2f
    state.borderRadii[CssInlinePropsState.RADIUS_TOP_START] = InlineLength(50f, isPercent = true)
    state.borderRadii[CssInlinePropsState.RADIUS_BOTTOM_RIGHT] = InlineLength(8f, isPercent = false)

    // LTR: start -> left (side 3), end -> right (side 1), topStart -> topLeft (corner 0).
    val ltr = state.buildSnapshot(200f, 80f, isRtl = false)
    assertTrue(ltr.hasBoundsDependentInline)
    assertEquals(StyleValue.Number(1f), ltr.records[SID.BORDER_WIDTH.first + 0]) // top
    assertEquals(StyleValue.Number(2f), ltr.records[SID.BORDER_WIDTH.first + 1]) // right
    assertEquals(StyleValue.Number(1f), ltr.records[SID.BORDER_WIDTH.first + 2]) // bottom
    assertEquals(StyleValue.Number(4f), ltr.records[SID.BORDER_WIDTH.first + 3]) // left
    // Implicit solid border style when borderWidth is set without borderStyle.
    assertEquals(StyleValue.Keyword(CssLineStyle.SOLID.code), ltr.records[SID.BORDER_STYLE.first + 0])
    // 50% of min(200, 80) = 40dp
    assertEquals(StyleValue.Number(40f), ltr.records[SID.BORDER_RADIUS.first + 0])
    assertEquals(StyleValue.Number(8f), ltr.records[SID.BORDER_RADIUS.first + 2])

    // RTL: start -> right (side 1), end -> left (side 3), topStart -> topRight (corner 1).
    val rtl = state.buildSnapshot(100f, 60f, isRtl = true)
    assertEquals(StyleValue.Number(4f), rtl.records[SID.BORDER_WIDTH.first + 1]) // right
    assertEquals(StyleValue.Number(2f), rtl.records[SID.BORDER_WIDTH.first + 3]) // left
    // 50% of min(100, 60) = 30dp on topRight (corner 1)
    assertEquals(StyleValue.Number(30f), rtl.records[SID.BORDER_RADIUS.first + 1])
  }

  @Test
  fun shadowsOutlinesFiltersTransformOverflowAndBlendModeEncodeCorrectly() {
    val state = CssInlinePropsState()
    state.opacitySet = true
    state.opacity = 0.75f
    state.overflowCode = CssOverflow.HIDDEN.code
    state.boxShadows = listOf(
      InlineBoxShadow(2f, 4f, 8f, 1f, inset = true, argbColor = 0x80112233.toInt()),
    )
    state.outlineWidth = 3f
    state.outlineStyleCode = CssLineStyle.DASHED.code
    state.outlineColorArgb = 0xFF00FF00.toInt()
    state.outlineOffset = 2f
    state.filters = listOf(
      InlineFilter.Amount(CssFilterOp.OPACITY, 0.5f),
      InlineFilter.DropShadow(1f, 2f, 3f, argbColor = 0xFF102030.toInt()),
    )
    state.mixBlendModeCode = CssBlendMode.MULTIPLY.code
    state.hasTransform = true
    val mat = List(16) { if (it % 5 == 0) 1f else 0f }

    val snap = state.buildSnapshot(120f, 60f, isRtl = false, resolvedTransformMatrix3d = mat)
    assertTrue(snap.hasBoundsDependentInline)
    assertEquals(StyleValue.Number(0.75f), snap.records[SID.OPACITY])
    assertEquals(StyleValue.Keyword(CssOverflow.HIDDEN.code), snap.records[SID.OVERFLOW])
    assertEquals(StyleValue.Keyword(CssOverflow.HIDDEN.code), snap.records[SID.OVERFLOW_Y])
    assertEquals(
      StyleValue.Shadows(listOf(Shadow(2f, 4f, 8f, 1f, true, StyleValue.Rgba(0x11, 0x22, 0x33, 0x80)))),
      snap.records[SID.BOX_SHADOW],
    )
    assertEquals(StyleValue.Number(3f), snap.records[SID.OUTLINE_WIDTH])
    assertEquals(StyleValue.Keyword(CssLineStyle.DASHED.code), snap.records[SID.OUTLINE_STYLE])
    assertEquals(StyleValue.Rgba(0, 255, 0, 255), snap.records[SID.OUTLINE_COLOR])
    assertEquals(StyleValue.Number(2f), snap.records[SID.OUTLINE_OFFSET])
    assertEquals(
      StyleValue.Filters(
        listOf(
          Filter.Amount(CssFilterOp.OPACITY, 0.5f),
          Filter.DropShadow(1f, 2f, 6f, StyleValue.Rgba(0x10, 0x20, 0x30, 0xFF)),
        ),
      ),
      snap.records[SID.FILTER],
    )
    assertEquals(StyleValue.Keyword(CssBlendMode.MULTIPLY.code), snap.records[SID.MIX_BLEND_MODE])
    assertEquals(
      StyleValue.Transform3(listOf(Transform3Function(CssTransform3Op.MATRIX3D, mat))),
      snap.records[SID.TRANSFORM],
    )
  }

  @Test
  fun inlineSnapshotIntegratesWithInlineCascadeImportantOverrides() {
    val state = CssInlinePropsState()
    state.backgroundColorSet = true
    state.backgroundColorArgb = 0xFFFF0000.toInt() // red inline
    val snap = state.buildSnapshot(100f, 100f, isRtl = false)

    val cascade = InlineCascade()
    val initDelta = cascade.applyInlineChanges(snap.records.entries.map { it.key to it.value })
    assertEquals(listOf(StyleRecord(SID.BACKGROUND_COLOR, StyleValue.Rgba(255, 0, 0, 255))), initDelta)

    // `!important` CSS overrides inline red with blue.
    val cssImportant = cascade.filterCssBatch(listOf(StyleRecord(SID.BACKGROUND_COLOR, StyleValue.Rgba(0, 0, 255, 255))))
    assertEquals(listOf(StyleRecord(SID.BACKGROUND_COLOR, StyleValue.Rgba(0, 0, 255, 255))), cssImportant)

    // When `!important` CSS is removed, inline red returns automatically.
    val cssRemoved = cascade.filterCssBatch(listOf(StyleRecord(SID.BACKGROUND_COLOR, StyleValue.Null)))
    assertEquals(listOf(StyleRecord(SID.BACKGROUND_COLOR, StyleValue.Rgba(255, 0, 0, 255))), cssRemoved)
  }

  @Test
  fun explicitTransparentOutlineColorAndZeroOutlineOffsetEncode() {
    val state = CssInlinePropsState()
    state.outlineColorArgb = 0 // explicit 'transparent'
    state.outlineOffset = 0f

    val snap = state.buildSnapshot(100f, 50f, isRtl = false)
    assertEquals(StyleValue.Rgba(0, 0, 0, 0), snap.records[SID.OUTLINE_COLOR])
    assertEquals(StyleValue.Number(0f), snap.records[SID.OUTLINE_OFFSET])

    // Removing the inline props omits both records so CSS values take effect again.
    state.outlineColorArgb = null
    state.outlineOffset = null
    val cleared = state.buildSnapshot(100f, 50f, isRtl = false)
    assertNull(cleared.records[SID.OUTLINE_COLOR])
    assertNull(cleared.records[SID.OUTLINE_OFFSET])
  }

  @Test
  fun nativeBackgroundFeedbackTransitionsAcrossCssPaintOwnership() {
    val feedback = NativeFeedbackState()
    assertEquals(NativeFeedbackSlot.NONE, feedback.activeSlot(hasCssPaint = false))
    assertEquals(NativeFeedbackSlot.NONE, feedback.activeSlot(hasCssPaint = true))

    // 1. Mount in `NO` mode with `nativeBackgroundAndroid` (e.g. <TouchableNativeFeedback>).
    feedback.hasNativeBackground = true
    assertTrue(feedback.shouldDelegateNativeBackgroundToSuper(hasCssPaint = false))
    assertEquals(NativeFeedbackSlot.RN_NATIVE_BACKGROUND, feedback.activeSlot(hasCssPaint = false))

    // 2. Transition `NO -> YES`: ripple moves to `CssPaint`-safe foreground slot; never delegates to super.
    assertFalse(feedback.shouldDelegateNativeBackgroundToSuper(hasCssPaint = true))
    assertEquals(NativeFeedbackSlot.CSS_PAINT_FOREGROUND_RIPPLE, feedback.activeSlot(hasCssPaint = true))

    // 3. Update `nativeBackgroundAndroid` while `YES`: stays in foreground ripple slot, never calls super.
    feedback.hasNativeBackground = true
    assertFalse(feedback.shouldDelegateNativeBackgroundToSuper(hasCssPaint = true))
    assertEquals(NativeFeedbackSlot.CSS_PAINT_FOREGROUND_RIPPLE, feedback.activeSlot(hasCssPaint = true))

    // 4. `nativeForegroundAndroid` takes precedence over `nativeBackgroundAndroid` without dropping it.
    feedback.hasNativeForeground = true
    assertFalse(feedback.shouldDelegateNativeForegroundToSuper(hasCssPaint = true))
    assertEquals(NativeFeedbackSlot.CSS_PAINT_FOREGROUND_NATIVE, feedback.activeSlot(hasCssPaint = true))
    feedback.hasNativeForeground = false
    assertEquals(NativeFeedbackSlot.CSS_PAINT_FOREGROUND_RIPPLE, feedback.activeSlot(hasCssPaint = true))

    // 5. Transition `YES -> NO`: restores delegation back to `ReactViewManager.setNativeBackground`.
    assertTrue(feedback.shouldDelegateNativeBackgroundToSuper(hasCssPaint = false))
    assertEquals(NativeFeedbackSlot.RN_NATIVE_BACKGROUND, feedback.activeSlot(hasCssPaint = false))

    // 6. Clear `nativeBackgroundAndroid` while `YES` removes ripple cleanly.
    feedback.hasNativeBackground = false
    assertEquals(NativeFeedbackSlot.NONE, feedback.activeSlot(hasCssPaint = true))

    // 7. Recycle resets all tracked feedback flags.
    feedback.hasNativeBackground = true
    feedback.hasNativeForeground = true
    feedback.reset()
    assertFalse(feedback.hasNativeBackground)
    assertFalse(feedback.hasNativeForeground)
    assertEquals(NativeFeedbackSlot.NONE, feedback.activeSlot(hasCssPaint = false))
    assertEquals(NativeFeedbackSlot.NONE, feedback.activeSlot(hasCssPaint = true))
  }

  @Test
  fun hasAnyInlineVisualFastPathTracksEveryVisualFieldAndReturnsEmptySnapshotWhenClean() {
    val state = CssInlinePropsState()
    assertFalse(state.hasAnyInlineVisual)
    val empty = state.buildSnapshot(100f, 100f, isRtl = false)
    assertTrue(empty === CssInlinePropsState.EMPTY_SNAPSHOT)
    assertTrue(empty.records.isEmpty())
    assertFalse(empty.hasBoundsDependentInline)

    // Default/no-op values stay on the fast path.
    state.opacitySet = true
    state.opacity = 1f
    state.overflowCode = CssOverflow.VISIBLE.code
    state.mixBlendModeCode = CssBlendMode.NORMAL.code
    assertFalse(state.hasAnyInlineVisual)
    assertTrue(state.buildSnapshot(100f, 100f, isRtl = false) === CssInlinePropsState.EMPTY_SNAPSHOT)

    // Every non-trivial visual field flips hasAnyInlineVisual to true and clears on reset().
    val mutators: List<(CssInlinePropsState) -> Unit> = listOf(
      { it.backgroundColorSet = true },
      { it.opacitySet = true; it.opacity = 0.5f },
      { it.borderStyleCode = CssLineStyle.SOLID.code },
      { it.overflowCode = CssOverflow.HIDDEN.code },
      { it.boxShadows = listOf(InlineBoxShadow(0f, 2f, 4f, 0f, false, 0xFF000000.toInt())) },
      { it.outlineWidth = 2f },
      { it.outlineColorArgb = 0xFF000000.toInt() },
      { it.outlineOffset = 1f },
      { it.hasTransform = true },
      { it.filters = listOf(InlineFilter.Amount(CssFilterOp.BLUR, 4f)) },
      { it.mixBlendModeCode = CssBlendMode.MULTIPLY.code },
      { it.borderWidths[CssInlinePropsState.EDGE_TOP] = 1f },
      { it.borderColors[CssInlinePropsState.EDGE_LEFT] = 0xFF112233.toInt() },
      { it.borderRadii[CssInlinePropsState.RADIUS_BOTTOM_RIGHT] = InlineLength(8f, false) },
    )
    for (mutate in mutators) {
      state.reset()
      assertFalse(state.hasAnyInlineVisual)
      mutate(state)
      assertTrue(state.hasAnyInlineVisual)
    }
    state.reset()
    assertFalse(state.hasAnyInlineVisual)
    assertTrue(state.buildSnapshot(100f, 100f, isRtl = false) === CssInlinePropsState.EMPTY_SNAPSHOT)
  }
}
