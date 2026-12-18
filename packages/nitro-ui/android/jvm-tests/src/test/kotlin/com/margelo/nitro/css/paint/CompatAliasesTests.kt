package com.margelo.nitro.css.paint

import kotlin.test.Test
import kotlin.test.assertEquals

/** Verifies public compatibility aliases kept for external NitroUI consumers (e.g. `HybridCssProbe`). */
class CompatAliasesTests {
  @Test
  fun cssLineStyleAliasMatchesCanonicalEnum() {
    assertEquals(com.nucss.paint.CssLineStyle.SOLID, CssLineStyle.fromCode(com.nucss.paint.CssLineStyle.SOLID.code))
    assertEquals(com.nucss.paint.CssLineStyle.DASHED, CssLineStyle.fromCode(com.nucss.paint.CssLineStyle.DASHED.code))
  }
}
