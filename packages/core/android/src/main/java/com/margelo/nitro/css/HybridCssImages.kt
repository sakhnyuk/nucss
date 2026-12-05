package com.margelo.nitro.css

import com.margelo.nitro.renderer.HybridImageLoaderSpec

/**
 * The images of the stylesheet's table for the painter (`CssImages.nitro.ts`): the JS side gives each image's loader
 * by its index (`src/images.ts`); [CssImages] loads and draws them.
 */
class HybridCssImages : HybridCssImagesSpec() {
  override fun setImage(index: Double, loader: HybridImageLoaderSpec?) {
    CssImages.set(index.toInt(), loader)
  }

  override fun setCount(count: Double) {
    CssImages.setCount(count.toInt())
  }

  companion object : HybridCssImagesSpec.Companion {
    override fun constructor() = HybridCssImages()
  }
}
