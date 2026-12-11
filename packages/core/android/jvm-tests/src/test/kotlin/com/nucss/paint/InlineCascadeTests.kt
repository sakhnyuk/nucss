package com.nucss.paint

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class InlineCascadeTests {
  private val red = StyleValue.Rgba(255, 0, 0, 255)
  private val green = StyleValue.Rgba(0, 255, 0, 255)
  private val blue = StyleValue.Rgba(0, 0, 255, 255)
  private val transparent = StyleValue.Rgba(0, 0, 0, 0)

  @Test
  fun normalCssNullIsDroppedWhileInlineValueIsActive() {
    val cascade = InlineCascade()
    val applied = cascade.applyInlineChanges(listOf(SID.BACKGROUND_COLOR to red))
    assertEquals(listOf(StyleRecord(SID.BACKGROUND_COLOR, red)), applied)
    assertTrue(cascade.contains(SID.BACKGROUND_COLOR))

    // Normal CSS yields to inline by sending `Null`: cascade must drop it so inline stays painted.
    assertNull(cascade.onCssNull(SID.BACKGROUND_COLOR))
    assertEquals(
      emptyList<StyleRecord>(),
      cascade.filterCssBatch(listOf(StyleRecord(SID.BACKGROUND_COLOR, StyleValue.Null))),
    )
  }

  @Test
  fun importantCssOverridesInlineAndRestoresInlineWhenRemoved() {
    val cascade = InlineCascade()
    cascade.applyInlineChanges(listOf(SID.BACKGROUND_COLOR to red))

    // `!important` CSS arrives as non-null value while inline is active.
    val importantBatch = cascade.filterCssBatch(listOf(StyleRecord(SID.BACKGROUND_COLOR, blue)))
    assertEquals(listOf(StyleRecord(SID.BACKGROUND_COLOR, blue)), importantBatch)
    assertTrue(cascade.importantOverridden.contains(SID.BACKGROUND_COLOR))

    // Updating inline while `!important` owns the property stores the new inline value without painting.
    val inlineUpdateUnderImportant = cascade.applyInlineChanges(listOf(SID.BACKGROUND_COLOR to green))
    assertEquals(emptyList<StyleRecord>(), inlineUpdateUnderImportant)
    assertEquals(green, cascade.values[SID.BACKGROUND_COLOR])

    // When `!important` CSS is removed (CSS sends `Null`), the latest inline value (`green`) returns.
    val restored = cascade.filterCssBatch(listOf(StyleRecord(SID.BACKGROUND_COLOR, StyleValue.Null)))
    assertEquals(listOf(StyleRecord(SID.BACKGROUND_COLOR, green)), restored)
    assertFalse(cascade.importantOverridden.contains(SID.BACKGROUND_COLOR))

    // A subsequent CSS `Null` is dropped again because inline now owns the property.
    assertEquals(
      emptyList<StyleRecord>(),
      cascade.filterCssBatch(listOf(StyleRecord(SID.BACKGROUND_COLOR, StyleValue.Null))),
    )
  }

  @Test
  fun streamingPrimitiveHooksMatchFilterCssBatch() {
    val cascade = InlineCascade()
    cascade.applyInlineChanges(listOf(SID.BACKGROUND_COLOR to transparent))

    // Normal CSS Null dropped.
    assertNull(cascade.onCssNull(SID.BACKGROUND_COLOR))

    // `!important` CSS non-null marks override.
    cascade.onCssNonNull(SID.BACKGROUND_COLOR)
    assertTrue(cascade.importantOverridden.contains(SID.BACKGROUND_COLOR))

    // Removing `!important` restores explicit `transparent` inline value.
    assertEquals(transparent, cascade.onCssNull(SID.BACKGROUND_COLOR))
    assertFalse(cascade.importantOverridden.contains(SID.BACKGROUND_COLOR))

    // Non-inline style passes `Null` through unchanged.
    assertEquals(StyleValue.Null, cascade.onCssNull(SID.OPACITY))
  }

  @Test
  fun removingInlineUnderImportantDoesNotEmitNull() {
    val cascade = InlineCascade()
    cascade.applyInlineChanges(listOf(SID.OPACITY to StyleValue.Number(0.5f)))
    cascade.onCssNonNull(SID.OPACITY)

    // Removing inline while `!important` CSS owns the style must NOT emit Null (keeps `!important` painted).
    val delta = cascade.applyInlineChanges(listOf(SID.OPACITY to null))
    assertEquals(emptyList<StyleRecord>(), delta)
    assertFalse(cascade.contains(SID.OPACITY))
    assertFalse(cascade.importantOverridden.contains(SID.OPACITY))
  }

  @Test
  fun removingInlineWithoutImportantEmitsNullAndIdenticalValueIsNoOp() {
    val cascade = InlineCascade()
    assertEquals(
      listOf(StyleRecord(SID.OPACITY, StyleValue.Number(0.4f))),
      cascade.applyInlineChanges(listOf(SID.OPACITY to StyleValue.Number(0.4f))),
    )
    // Duplicate value is a no-op.
    assertEquals(
      emptyList<StyleRecord>(),
      cascade.applyInlineChanges(listOf(SID.OPACITY to StyleValue.Number(0.4f))),
    )
    // Removing inline emits `Null`.
    assertEquals(
      listOf(StyleRecord(SID.OPACITY, StyleValue.Null)),
      cascade.applyInlineChanges(listOf(SID.OPACITY to null)),
    )
    assertTrue(cascade.isEmpty)
  }

  @Test
  fun clearRemovesValuesAndImportantTracking() {
    val cascade = InlineCascade()
    cascade.applyInlineChanges(listOf(SID.BACKGROUND_COLOR to red, SID.OPACITY to StyleValue.Number(0.2f)))
    cascade.onCssNonNull(SID.BACKGROUND_COLOR)
    cascade.clear()

    assertTrue(cascade.isEmpty)
    assertEquals(StyleValue.Null, cascade.onCssNull(SID.BACKGROUND_COLOR))
    assertEquals(StyleValue.Null, cascade.onCssNull(SID.OPACITY))
  }
}
