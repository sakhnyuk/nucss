package com.margelo.nitro.css

import com.margelo.nitro.renderer.HybridImageLoaderSpec
import com.margelo.nitro.renderer.NativeImage
import com.nucss.paint.CssImageLoader
import com.nucss.paint.CssImageSource
import com.nucss.paint.CssImages

/** Wraps NitroUI's [HybridImageLoaderSpec] behind the platform-neutral [CssImageLoader] contract. */
private class NitroImageLoader(val spec: HybridImageLoaderSpec) : CssImageLoader {
  override fun isSameLoader(other: CssImageLoader): Boolean =
    other is NitroImageLoader && other.spec === spec

  override fun loadImage(onResult: (image: CssImageSource?, error: String?) -> Unit) {
    spec.loadImage()
      .then { image ->
        val native = image as? NativeImage
        if (native != null) {
          onResult(CssImageSource { native.makeDrawable() }, null)
        } else {
          onResult(null, "isn't a native image")
        }
      }
      .catch { error ->
        onResult(null, "can't be loaded (${error.message}); a new SVG shows after the app is built again")
      }
  }
}

/**
 * The images of the stylesheet's table for the painter (`CssImages.nitro.ts`): the JS side gives each image's loader
 * by its index (`src/images.ts`); [CssImages] loads and draws them.
 */
class HybridCssImages : HybridCssImagesSpec() {
  init {
    NitroCssPaintHost.install()
  }

  override fun setImage(index: Double, loader: HybridImageLoaderSpec?) {
    CssImages.set(index.toInt(), loader?.let(::NitroImageLoader))
  }

  override fun setCount(count: Double) {
    CssImages.setCount(count.toInt())
  }

  companion object : HybridCssImagesSpec.Companion {
    override fun constructor() = HybridCssImages()
  }
}
