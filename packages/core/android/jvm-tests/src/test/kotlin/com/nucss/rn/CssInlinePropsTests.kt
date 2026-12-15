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
import com.nucss.paint.dispatchMixBlendMode
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder

class CssInlinePropsTests {
  @Test
  fun paintBlendModeFollowsCssInlineRestorationAndReset() {
    val id = SID.MIX_BLEND_MODE
    val plus = StyleValue.Keyword(CssBlendMode.PLUS_LIGHTER.code)
    val multiply = StyleValue.Keyword(CssBlendMode.MULTIPLY.code)
    val cascade = InlineCascade()
    val writes = mutableListOf<String?>()
    fun paint(records: List<StyleRecord>) {
      for (record in records) {
        assertEquals(id, record.id)
        assertTrue(dispatchMixBlendMode(record.value) { code ->
          writes.add(code?.let { CssInlinePropsState.mixBlendModeCodeToString(it) })
        })
      }
    }
    fun css(value: StyleValue) = paint(cascade.filterCssBatch(listOf(StyleRecord(id, value))))
    fun inlineMode(value: StyleValue?) = paint(cascade.applyInlineChanges(listOf(id to value)))

    css(plus)
    css(StyleValue.Null)
    inlineMode(multiply)
    css(plus) // !important overrides inline
    css(StyleValue.Null) // restore multiply
    css(StyleValue.Null) // already inline, no write
    inlineMode(null)
    inlineMode(plus)
    inlineMode(StyleValue.Keyword(CssBlendMode.NORMAL.code))
    inlineMode(null)
    assertEquals(listOf("plus-lighter", null, "multiply", "plus-lighter", "multiply", null,
      "plus-lighter", "normal", null), writes)

    // An unsupported host retains the warning for non-null values only.
    assertFalse(dispatchMixBlendMode(plus) { false })
    assertTrue(dispatchMixBlendMode(StyleValue.Null) { false })
  }

  @Test
  fun paintBlendModeClearsOnNullStateAndRecycle() {
    val owner = CssPaintOwnershipTracker()
    val baseline = BaselineBufferBuilder()
      .u8(InlineBaselineCodec.TAG_MIX_BLEND_MODE).u8(CssBlendMode.PLUS_LIGHTER.code)
      .build()
    owner.onEnterCssPaint(baseline)
    val cascade = InlineCascade()
    val id = SID.MIX_BLEND_MODE
    val snapshot = owner.inlinePropsOrNull!!.buildSnapshot(50f, 40f, isRtl = false)
    cascade.applyInlineChanges(listOf(id to snapshot.records[id]))
    cascade.onCssNonNull(id)
    var mode: Int? = CssBlendMode.MULTIPLY.code
    fun resetPaint() {
      cascade.clear()
      dispatchMixBlendMode(StyleValue.Null) { mode = it; true }
    }
    handleNullCssViewState(
      inCreateView = false,
      hasCssPaint = owner.hasCssPaint,
      clearCreatedWithCommittedProps = {},
      resetCssPaint = {
        resetPaint()
        assertNull(mode)
        mode = owner.onExitCssPaint()?.mixBlendModeCode
      },
      resetRevisions = {},
    )
    assertEquals(CssBlendMode.PLUS_LIGHTER.code, mode)
    owner.onEnterCssPaint(null)
    resetPaint()
    owner.resetForRecycle()
    assertNull(mode)
    assertTrue(cascade.isEmpty)
    assertNull(owner.inlinePropsOrNull)
    assertFalse(owner.hasCssPaint)
  }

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

    // Every explicitly set visual field (including explicit default-matching overrides like
    // `opacity: 1`, `overflow: 'visible'`, `outlineWidth: 0`, `mixBlendMode: 'normal'`) flips
    // hasAnyInlineVisual to true and clears on reset().
    val mutators: List<(CssInlinePropsState) -> Unit> = listOf(
      { it.backgroundColorSet = true },
      { it.opacitySet = true; it.opacity = 1f },
      { it.opacitySet = true; it.opacity = 0.5f },
      { it.borderStyleCode = CssLineStyle.SOLID.code },
      { it.overflowCode = CssOverflow.VISIBLE.code },
      { it.overflowCode = CssOverflow.HIDDEN.code },
      { it.boxShadows = listOf(InlineBoxShadow(0f, 2f, 4f, 0f, false, 0xFF000000.toInt())) },
      { it.outlineWidth = 0f },
      { it.outlineWidth = 2f },
      { it.outlineStyleCode = CssLineStyle.SOLID.code },
      { it.outlineColorArgb = 0xFF000000.toInt() },
      { it.outlineOffset = 1f },
      { it.hasTransform = true },
      { it.filters = listOf(InlineFilter.Amount(CssFilterOp.BLUR, 4f)) },
      { it.mixBlendModeCode = CssBlendMode.NORMAL.code },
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

  private class BaselineBufferBuilder {
    private val out = ByteArrayOutputStream()
    private val tmp4 = ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN)

    fun u8(v: Int): BaselineBufferBuilder {
      out.write(v and 0xFF)
      return this
    }

    fun i32(v: Int): BaselineBufferBuilder {
      tmp4.clear()
      tmp4.putInt(v)
      out.write(tmp4.array(), 0, 4)
      return this
    }

    fun f32(v: Float): BaselineBufferBuilder {
      tmp4.clear()
      tmp4.putFloat(v)
      out.write(tmp4.array(), 0, 4)
      return this
    }

    fun build(): ByteBuffer = ByteBuffer.wrap(out.toByteArray()).order(ByteOrder.LITTLE_ENDIAN)
  }

  @Test
  fun nativePaintViewWithCssVisualsNeverAllocatesInlineProps() {
    val ownership = CssPaintOwnershipTracker()
    assertFalse(ownership.hasCssPaint)
    assertNull(ownership.inlinePropsOrNull)

    // CSS `backgroundColor`, `borderRadius`, and `opacity` delivered in NativePaint mode must not allocate.
    ownership.onVisualPropUpdate { ip ->
      ip.backgroundColorSet = true
      ip.backgroundColorArgb = 0xFFFF0000.toInt()
      ip.borderRadii[CssInlinePropsState.RADIUS_ALL] = InlineLength(12f, isPercent = false)
      ip.opacitySet = true
      ip.opacity = 0.8f
    }

    assertNull(ownership.inlinePropsOrNull)
  }

  @Test
  fun nativePaintToCssPaintWithoutInlineStyleDoesNotLeakPriorCssBackground() {
    val ownership = CssPaintOwnershipTracker()

    // 1. Mount in NativePaint with CSS `bg-red-500` (no author inline style).
    ownership.onVisualPropUpdate { ip ->
      ip.backgroundColorSet = true
      ip.backgroundColorArgb = 0xFFFF0000.toInt()
    }
    assertNull(ownership.inlinePropsOrNull)

    // 2. Transition NativePaint -> CssPaint (e.g. className switches to `bg-gradient`); C++ baseline has no inline props.
    ownership.onEnterCssPaint(baselineInlineBuffer = null)
    assertTrue(ownership.hasCssPaint)
    assertNull(ownership.inlinePropsOrNull)

    // InlineCascade stays empty: new CSS gradient/background is never overridden by stale CSS red.
    val cascade = InlineCascade()
    val snap = ownership.inlinePropsOrNull?.buildSnapshot(100f, 100f, isRtl = false)
      ?: CssInlinePropsState.EMPTY_SNAPSHOT
    assertTrue(snap.records.isEmpty())
    val cssBg = listOf(StyleRecord(SID.BACKGROUND_COLOR, StyleValue.Rgba(0, 128, 255, 255)))
    assertEquals(cssBg, cascade.filterCssBatch(cssBg))
  }

  @Test
  fun nativePaintToCssPaintPreservesAuthorInlineBackgroundOverCssAndHonorsImportant() {
    val ownership = CssPaintOwnershipTracker()

    // 1. NativePaint with CSS `bg-red` + author inline `style={{ backgroundColor: 'blue' }}`.
    ownership.onVisualPropUpdate { ip ->
      ip.backgroundColorSet = true
      ip.backgroundColorArgb = 0xFF0000FF.toInt()
    }
    assertNull(ownership.inlinePropsOrNull)

    // 2. Transition NativePaint -> CssPaint: C++ baseline encodes author inline blue.
    val baseline = BaselineBufferBuilder()
      .u8(InlineBaselineCodec.TAG_BACKGROUND_COLOR).i32(0xFF0000FF.toInt())
      .build()
    ownership.onEnterCssPaint(baseline)
    assertTrue(ownership.hasCssPaint)
    val ip = ownership.inlinePropsOrNull
    assertNotNull(ip)
    assertTrue(ip!!.backgroundColorSet)
    assertEquals(0xFF0000FF.toInt(), ip.backgroundColorArgb)

    // Inline blue overrides normal CSS (filtered out via InlineCascade) and returns after `!important` clears.
    val snap = ip.buildSnapshot(120f, 60f, isRtl = false)
    val cascade = InlineCascade()
    val initDelta = cascade.applyInlineChanges(snap.records.entries.map { it.key to it.value })
    assertEquals(listOf(StyleRecord(SID.BACKGROUND_COLOR, StyleValue.Rgba(0, 0, 255, 255))), initDelta)

    // `!important` CSS green overrides inline blue.
    val importantGreen = cascade.filterCssBatch(
      listOf(StyleRecord(SID.BACKGROUND_COLOR, StyleValue.Rgba(0, 255, 0, 255))),
    )
    assertEquals(listOf(StyleRecord(SID.BACKGROUND_COLOR, StyleValue.Rgba(0, 255, 0, 255))), importantGreen)

    // Removing `!important` CSS restores inline blue automatically.
    val restoredBlue = cascade.filterCssBatch(listOf(StyleRecord(SID.BACKGROUND_COLOR, StyleValue.Null)))
    assertEquals(listOf(StyleRecord(SID.BACKGROUND_COLOR, StyleValue.Rgba(0, 0, 255, 255))), restoredBlue)
  }

  @Test
  fun initialCssPaintMountHydratesFromBaselineAndSurvivesDeltaUpdateAndReverseTransitionAndRecycle() {
    val ownership = CssPaintOwnershipTracker()

    // Initial mount in CssPaint: `updateProperties` runs while `hasCssPaint == false`, so inlineProps stays null.
    ownership.onVisualPropUpdate { ip ->
      ip.backgroundColorSet = true
      ip.backgroundColorArgb = 0
    }
    assertNull(ownership.inlinePropsOrNull)

    // `updateState` enters CssPaint and hydrates from C++ baselineProps (transparent bg + 50% topStart radius + opacity 0.6).
    val baseline = BaselineBufferBuilder()
      .u8(InlineBaselineCodec.TAG_BACKGROUND_COLOR).i32(0)
      .u8(InlineBaselineCodec.TAG_BORDER_RADIUS).u8(CssInlinePropsState.RADIUS_TOP_START).u8(1).f32(50f)
      .u8(InlineBaselineCodec.TAG_OPACITY).f32(0.6f)
      .build()
    ownership.onEnterCssPaint(baseline)

    // Subsequent delta update while in CssPaint changes only opacity to 0.9; transparent bg & radius stay intact.
    ownership.onVisualPropUpdate { ip ->
      ip.opacitySet = true
      ip.opacity = 0.9f
    }
    val snapRtl = ownership.inlinePropsOrNull!!.buildSnapshot(100f, 60f, isRtl = true)
    assertTrue(snapRtl.hasBoundsDependentInline)
    assertEquals(StyleValue.Rgba(0, 0, 0, 0), snapRtl.records[SID.BACKGROUND_COLOR])
    assertEquals(StyleValue.Number(30f), snapRtl.records[SID.BORDER_RADIUS.first + 1]) // RTL topStart -> topRight
    assertEquals(StyleValue.Number(0.9f), snapRtl.records[SID.OPACITY])

    // Reverse transition CssPaint -> NativePaint: UpdatePropsMountItem delivers new NativePaint CSS bg-green
    // right before UpdateStateMountItem exits CssPaint.
    ownership.onVisualPropUpdate { ip ->
      ip.backgroundColorSet = true
      ip.backgroundColorArgb = 0xFF00FF00.toInt()
    }
    val toRestore = ownership.onExitCssPaint()
    assertFalse(ownership.hasCssPaint)
    assertNull(ownership.inlinePropsOrNull)
    assertNotNull(toRestore)
    assertEquals(0xFF00FF00.toInt(), toRestore!!.backgroundColorArgb)

    // Re-entering CssPaint later with clean baseline does NOT inherit the old CSS green.
    ownership.onEnterCssPaint(baselineInlineBuffer = null)
    assertNull(ownership.inlinePropsOrNull)

    // Recycling resets ownership cleanly.
    ownership.onVisualPropUpdate { ip ->
      ip.backgroundColorSet = true
      ip.backgroundColorArgb = 0xFF123456.toInt()
    }
    ownership.resetForRecycle()
    assertFalse(ownership.hasCssPaint)
    assertNull(ownership.inlinePropsOrNull)
  }

  @Test
  fun inlineBaselineCodecRoundTripsAllSupportedVisualTagsAndStringConversions() {
    val buf = BaselineBufferBuilder()
      .u8(InlineBaselineCodec.TAG_BACKGROUND_COLOR).i32(0x80112233.toInt())
      .u8(InlineBaselineCodec.TAG_OPACITY).f32(0.45f)
      .u8(InlineBaselineCodec.TAG_BORDER_WIDTH).u8(CssInlinePropsState.EDGE_START).f32(3f)
      .u8(InlineBaselineCodec.TAG_BORDER_COLOR).u8(CssInlinePropsState.EDGE_END).i32(0xFFABCDEF.toInt())
      .u8(InlineBaselineCodec.TAG_BORDER_STYLE).u8(CssLineStyle.DASHED.code)
      .u8(InlineBaselineCodec.TAG_BORDER_RADIUS).u8(CssInlinePropsState.RADIUS_BOTTOM_LEFT).u8(0).f32(14f)
      .u8(InlineBaselineCodec.TAG_OVERFLOW).u8(CssOverflow.HIDDEN.code)
      .u8(InlineBaselineCodec.TAG_BOX_SHADOWS).u8(1)
        .f32(1f).f32(2f).f32(6f).f32(0.5f).u8(1).u8(1).i32(0xFF223344.toInt())
      .u8(InlineBaselineCodec.TAG_OUTLINE_WIDTH).f32(2f)
      .u8(InlineBaselineCodec.TAG_OUTLINE_STYLE).u8(CssLineStyle.DOTTED.code)
      .u8(InlineBaselineCodec.TAG_OUTLINE_COLOR).i32(0xFF00AA00.toInt())
      .u8(InlineBaselineCodec.TAG_OUTLINE_OFFSET).f32(4f)
      .u8(InlineBaselineCodec.TAG_FILTERS).u8(2)
        .u8(InlineBaselineCodec.FILTER_KIND_AMOUNT).u8(CssFilterOp.BLUR.code).f32(5f)
        .u8(InlineBaselineCodec.FILTER_KIND_DROP_SHADOW).f32(2f).f32(3f).f32(4f).u8(1).i32(0xFF010203.toInt())
      .u8(InlineBaselineCodec.TAG_MIX_BLEND_MODE).u8(CssBlendMode.SCREEN.code)
      .u8(InlineBaselineCodec.TAG_BACKFACE_VISIBILITY).u8(1)
      .u8(InlineBaselineCodec.TAG_ELEVATION).f32(6f)
      .u8(InlineBaselineCodec.TAG_SHADOW_COLOR).i32(0xFF445566.toInt())
      .u8(InlineBaselineCodec.TAG_HAS_TRANSFORM)
      .build()

    val state = CssInlinePropsState()
    state.hydrateFromBaselineBuffer(buf)

    assertTrue(state.backgroundColorSet)
    assertEquals(0x80112233.toInt(), state.backgroundColorArgb)
    assertTrue(state.opacitySet)
    assertEquals(0.45f, state.opacity, 1e-5f)
    assertEquals(3f, state.borderWidths[CssInlinePropsState.EDGE_START])
    assertEquals(0xFFABCDEF.toInt(), state.borderColors[CssInlinePropsState.EDGE_END])
    assertEquals(CssLineStyle.DASHED.code, state.borderStyleCode)
    assertEquals(InlineLength(14f, isPercent = false), state.borderRadii[CssInlinePropsState.RADIUS_BOTTOM_LEFT])
    assertEquals(CssOverflow.HIDDEN.code, state.overflowCode)
    assertEquals(
      listOf(InlineBoxShadow(1f, 2f, 6f, 0.5f, inset = true, argbColor = 0xFF223344.toInt())),
      state.boxShadows,
    )
    assertEquals(2f, state.outlineWidth)
    assertEquals(CssLineStyle.DOTTED.code, state.outlineStyleCode)
    assertEquals(0xFF00AA00.toInt(), state.outlineColorArgb)
    assertEquals(4f, state.outlineOffset)
    assertEquals(
      listOf(
        InlineFilter.Amount(CssFilterOp.BLUR, 5f),
        InlineFilter.DropShadow(2f, 3f, 4f, 0xFF010203.toInt()),
      ),
      state.filters,
    )
    assertEquals(CssBlendMode.SCREEN.code, state.mixBlendModeCode)
    assertFalse(state.backfaceVisible)
    assertEquals(6f, state.elevation)
    assertEquals(0xFF445566.toInt(), state.shadowColorArgb)
    assertTrue(state.hasTransform)

    assertEquals("solid", CssInlinePropsState.lineStyleCodeToString(CssLineStyle.SOLID.code))
    assertEquals("dashed", CssInlinePropsState.lineStyleCodeToString(CssLineStyle.DASHED.code))
    assertEquals("dotted", CssInlinePropsState.lineStyleCodeToString(CssLineStyle.DOTTED.code))
    assertEquals("hidden", CssInlinePropsState.overflowCodeToString(CssOverflow.HIDDEN.code))
    assertEquals("scroll", CssInlinePropsState.overflowCodeToString(CssOverflow.SCROLL.code))
    assertEquals("clip", CssInlinePropsState.overflowCodeToString(CssOverflow.CLIP.code))
    assertEquals("screen", CssInlinePropsState.mixBlendModeCodeToString(CssBlendMode.SCREEN.code))
    assertEquals("plus-lighter", CssInlinePropsState.mixBlendModeCodeToString(CssBlendMode.PLUS_LIGHTER.code))
    assertEquals("normal", CssInlinePropsState.mixBlendModeCodeToString(CssBlendMode.NORMAL.code))
    assertEquals(CssBlendMode.NORMAL.code, CssInlinePropsState.parseMixBlendModeCode("normal"))
    assertNull(CssInlinePropsState.parseMixBlendModeCode(null))
  }

  @Test
  fun explicitDefaultMatchingInlineVisualsHydrateAndOverrideCssInInlineCascade() {
    val baseline = BaselineBufferBuilder()
      .u8(InlineBaselineCodec.TAG_BACKGROUND_COLOR).i32(0) // explicit 'transparent'
      .u8(InlineBaselineCodec.TAG_OPACITY).f32(1f) // explicit opacity: 1
      .u8(InlineBaselineCodec.TAG_BORDER_COLOR).u8(CssInlinePropsState.EDGE_ALL).i32(0) // transparent border
      .u8(InlineBaselineCodec.TAG_OVERFLOW).u8(CssOverflow.VISIBLE.code) // explicit overflow: 'visible'
      .u8(InlineBaselineCodec.TAG_OUTLINE_WIDTH).f32(0f) // explicit outlineWidth: 0
      .u8(InlineBaselineCodec.TAG_OUTLINE_STYLE).u8(CssLineStyle.SOLID.code) // explicit outlineStyle: 'solid'
      .u8(InlineBaselineCodec.TAG_OUTLINE_COLOR).i32(0) // explicit outlineColor: 'transparent'
      .u8(InlineBaselineCodec.TAG_OUTLINE_OFFSET).f32(0f) // explicit outlineOffset: 0
      .u8(InlineBaselineCodec.TAG_MIX_BLEND_MODE).u8(CssBlendMode.NORMAL.code) // explicit mixBlendMode: 'normal'
      .u8(InlineBaselineCodec.TAG_BACKFACE_VISIBILITY).u8(0) // explicit backfaceVisibility: 'visible'
      .u8(InlineBaselineCodec.TAG_ELEVATION).f32(0f) // explicit elevation: 0
      .u8(InlineBaselineCodec.TAG_SHADOW_COLOR).i32(0) // explicit shadowColor: 'transparent'
      .build()

    val state = CssInlinePropsState()
    state.backfaceVisible = false
    state.hydrateFromBaselineBuffer(baseline)

    assertTrue(state.backgroundColorSet)
    assertEquals(0, state.backgroundColorArgb)
    assertTrue(state.opacitySet)
    assertEquals(1f, state.opacity, 1e-5f)
    assertEquals(0, state.borderColors[CssInlinePropsState.EDGE_ALL])
    assertEquals(CssOverflow.VISIBLE.code, state.overflowCode)
    assertEquals(0f, state.outlineWidth)
    assertEquals(CssLineStyle.SOLID.code, state.outlineStyleCode)
    assertEquals(0, state.outlineColorArgb)
    assertEquals(0f, state.outlineOffset)
    assertEquals(CssBlendMode.NORMAL.code, state.mixBlendModeCode)
    assertTrue(state.backfaceVisible)
    assertEquals(0f, state.elevation)
    assertEquals(0, state.shadowColorArgb)

    val snap = state.buildSnapshot(100f, 50f, isRtl = false)
    assertEquals(StyleValue.Rgba(0, 0, 0, 0), snap.records[SID.BACKGROUND_COLOR])
    assertEquals(StyleValue.Number(1f), snap.records[SID.OPACITY])
    assertEquals(StyleValue.Rgba(0, 0, 0, 0), snap.records[SID.BORDER_COLOR.first])
    assertEquals(StyleValue.Keyword(CssOverflow.VISIBLE.code), snap.records[SID.OVERFLOW])
    assertEquals(StyleValue.Keyword(CssOverflow.VISIBLE.code), snap.records[SID.OVERFLOW_Y])
    assertEquals(StyleValue.Number(0f), snap.records[SID.OUTLINE_WIDTH])
    assertEquals(StyleValue.Keyword(CssLineStyle.SOLID.code), snap.records[SID.OUTLINE_STYLE])
    assertEquals(StyleValue.Rgba(0, 0, 0, 0), snap.records[SID.OUTLINE_COLOR])
    assertEquals(StyleValue.Number(0f), snap.records[SID.OUTLINE_OFFSET])
    assertEquals(StyleValue.Keyword(CssBlendMode.NORMAL.code), snap.records[SID.MIX_BLEND_MODE])

    // InlineCascade: explicit inline defaults emit initial paint records, survive CSS `Null` clears,
    // yield to `!important` CSS, and restore themselves once `!important` CSS is removed.
    val cascade = InlineCascade()
    val applied = cascade.applyInlineChanges(snap.records.entries.map { it.key to it.value })
    val appliedMap = applied.associate { it.id to it.value }
    assertEquals(StyleValue.Rgba(0, 0, 0, 0), appliedMap[SID.BACKGROUND_COLOR])
    assertEquals(StyleValue.Number(1f), appliedMap[SID.OPACITY])
    assertEquals(StyleValue.Keyword(CssOverflow.VISIBLE.code), appliedMap[SID.OVERFLOW])
    assertEquals(StyleValue.Number(0f), appliedMap[SID.OUTLINE_WIDTH])
    assertEquals(StyleValue.Keyword(CssBlendMode.NORMAL.code), appliedMap[SID.MIX_BLEND_MODE])

    // Non-overridden CSS `Null` clears are dropped so explicit inline defaults stay painted.
    val cssClears = listOf(
      StyleRecord(SID.BACKGROUND_COLOR, StyleValue.Null),
      StyleRecord(SID.OPACITY, StyleValue.Null),
      StyleRecord(SID.OVERFLOW, StyleValue.Null),
      StyleRecord(SID.OUTLINE_WIDTH, StyleValue.Null),
      StyleRecord(SID.MIX_BLEND_MODE, StyleValue.Null),
    )
    assertTrue(cascade.filterCssBatch(cssClears).isEmpty())

    // `!important` CSS overrides them; clearing `!important` restores each explicit inline default.
    val cssImportant = listOf(
      StyleRecord(SID.BACKGROUND_COLOR, StyleValue.Rgba(255, 0, 0, 255)),
      StyleRecord(SID.OPACITY, StyleValue.Number(0.4f)),
      StyleRecord(SID.OVERFLOW, StyleValue.Keyword(CssOverflow.HIDDEN.code)),
      StyleRecord(SID.OUTLINE_WIDTH, StyleValue.Number(3f)),
      StyleRecord(SID.MIX_BLEND_MODE, StyleValue.Keyword(CssBlendMode.MULTIPLY.code)),
    )
    assertEquals(cssImportant, cascade.filterCssBatch(cssImportant))
    val restored = cascade.filterCssBatch(cssClears).associate { it.id to it.value }
    assertEquals(StyleValue.Rgba(0, 0, 0, 0), restored[SID.BACKGROUND_COLOR])
    assertEquals(StyleValue.Number(1f), restored[SID.OPACITY])
    assertEquals(StyleValue.Keyword(CssOverflow.VISIBLE.code), restored[SID.OVERFLOW])
    assertEquals(StyleValue.Number(0f), restored[SID.OUTLINE_WIDTH])
    assertEquals(StyleValue.Keyword(CssBlendMode.NORMAL.code), restored[SID.MIX_BLEND_MODE])
  }

  @Test
  fun enterCssPaintReliesOnBaselineTransformAndSupportsExplicitEmptyTransformIdentity() {
    val ownership = CssPaintOwnershipTracker()

    // Baseline buffer carries backgroundColor only (no TAG_HAS_TRANSFORM) -> hasTransform stays false.
    val bgOnlyBaseline = BaselineBufferBuilder()
      .u8(InlineBaselineCodec.TAG_BACKGROUND_COLOR).i32(0xFF0000FF.toInt())
      .build()
    ownership.onEnterCssPaint(bgOnlyBaseline)
    val ip1 = ownership.inlinePropsOrNull
    assertNotNull(ip1)
    assertFalse(ip1!!.hasTransform)

    // Exit and re-enter with empty baseline -> inlineProps stays null.
    ownership.onExitCssPaint()
    ownership.onEnterCssPaint(baselineInlineBuffer = null)
    assertNull(ownership.inlinePropsOrNull)

    // Exit and re-enter with TAG_HAS_TRANSFORM (e.g. `style={{ transform: [] }}`) -> hasTransform
    // hydrates true and resolves to IDENTITY_MATRIX_3D to override CSS transform.
    ownership.onExitCssPaint()
    val tfBaseline = BaselineBufferBuilder()
      .u8(InlineBaselineCodec.TAG_HAS_TRANSFORM)
      .build()
    ownership.onEnterCssPaint(tfBaseline)
    val ip2 = ownership.inlinePropsOrNull
    assertNotNull(ip2)
    assertTrue(ip2!!.hasTransform)
    val snap = ip2.buildSnapshot(100f, 50f, isRtl = false, resolvedTransformMatrix3d = CssInlinePropsState.IDENTITY_MATRIX_3D)
    assertEquals(
      StyleValue.Transform3(listOf(Transform3Function(CssTransform3Op.MATRIX3D, CssInlinePropsState.IDENTITY_MATRIX_3D))),
      snap.records[SID.TRANSFORM],
    )
  }

  /**
   * What `ColorPropConverter.getColor(value, context, default)` does with the value it is given: a `Double` is an
   * ARGB number, a map is a platform color, and any other object is not a color and reads as the default.
   */
  private fun getColorLike(value: Any?, default: Int): Int =
    when (value) {
      is Double -> value.toInt()
      is Map<*, *> -> value["argb"] as Int
      else -> default
    }

  /** A color prop's `Dynamic`: its `ReadableType` name and the readers `colorPropValue` may call. */
  private class FakeDynamic(val typeName: String, val number: Double = 0.0, val map: Map<String, Int>? = null) {
    var reads = 0

    fun asDouble(): Double {
      reads++
      check(typeName == "Number") { "asDouble on $typeName" }
      return number
    }

    fun asMap(): Any? {
      reads++
      check(typeName == "Map") { "asMap on $typeName" }
      return map
    }
  }

  private fun inlineColor(dynamic: FakeDynamic, default: Int): Int =
    getColorLike(colorPropValue(dynamic.typeName, dynamic::asDouble, dynamic::asMap), default)

  @Test
  fun inlineColorPropReachesTheColorConverterAsANumberOrAMap() {
    val transparent = 0
    val blue = 0xff3b82f6.toInt() // RN sends Android colors as signed 32-bit ARGB numbers
    assertEquals(blue, inlineColor(FakeDynamic("Number", number = blue.toDouble()), transparent))
    // An explicit `transparent` is a color too, not a missing one.
    assertEquals(0, inlineColor(FakeDynamic("Number", number = 0.0), 0x11223344))

    val platform = 0x80112233.toInt()
    assertEquals(platform, inlineColor(FakeDynamic("Map", map = mapOf("argb" to platform)), transparent))

    // A value that is not a color reads as the default, and no reader runs on it.
    for (typeName in listOf("Null", "String", "Boolean", "Array")) {
      val dynamic = FakeDynamic(typeName)
      assertEquals(0x11223344, inlineColor(dynamic, 0x11223344))
      assertEquals(0, dynamic.reads)
    }
  }
}
