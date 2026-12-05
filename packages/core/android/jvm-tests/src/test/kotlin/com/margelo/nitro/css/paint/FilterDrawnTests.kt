// Which `drop-shadow()` of a `filter` list is drawn: the last, as on iOS and as the compiler's warning says. An
// earlier Android painter drew the first.

package com.margelo.nitro.css.paint

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class FilterDrawnTests {
  private val red = StyleValue.Rgba(255, 0, 0, 255)
  private val first = Filter.DropShadow(1f, 1f, 2f, red)
  private val last = Filter.DropShadow(4f, 4f, 8f, red)

  @Test
  fun theLastDropShadowOfAListIsDrawn() {
    val list = StyleValue.Filters(listOf(first, Filter.Amount(CssFilterOp.OPACITY, 0.5f), last))
    assertEquals(last, drawnDropShadow(list))
    assertEquals(first, drawnDropShadow(StyleValue.Filters(listOf(first))))
    assertNull(drawnDropShadow(StyleValue.Filters(listOf(Filter.Amount(CssFilterOp.OPACITY, 0.5f)))))
    assertNull(drawnDropShadow(StyleValue.Null))
    assertNull(drawnDropShadow(null))
  }
}
