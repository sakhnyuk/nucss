package com.margelo.nitro.css

import com.nucss.paint.CssFonts

/**
 * The faces of the stylesheet's `@font-face` rules for the painter (`CssFonts.nitro.ts`): the JS side registers each
 * `.css` file's faces (`src/fonts.ts`); [CssFonts] keeps them, loads the files and gives a text its typeface.
 */
class HybridCssFonts : HybridCssFontsSpec() {
  init {
    NitroCssPaintHost.install()
  }

  override fun setFaces(file: String, faces: String) {
    CssFonts.setFaces(file, faces)
  }

  override fun registerData(name: String, base64: String) {
    CssFonts.registerData(name, android.util.Base64.decode(base64, android.util.Base64.DEFAULT))
  }

  companion object : HybridCssFontsSpec.Companion {
    override fun constructor() = HybridCssFonts()
  }
}
