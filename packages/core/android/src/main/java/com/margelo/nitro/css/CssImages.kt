// The images of the stylesheet's table (`url()` in `background-image` and `mask-image`), for the painter: the
// loaders the app's bundle registered (`HybridCssImages`), each loaded once (NitroUI's `ImageLoader.loadImage`, a
// `NativeImage`), drawn at each tile's size through a drawable of the image (`makeDrawable`: a vector resource for an
// SVG, which stays sharp at any size). A layer whose image isn't there yet draws nothing and is drawn again when it
// arrives.
package com.margelo.nitro.css

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Rect
import android.graphics.drawable.BitmapDrawable
import android.graphics.drawable.Drawable
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.view.View
import com.margelo.nitro.renderer.HybridImageLoaderSpec
import com.margelo.nitro.renderer.NativeImage
import java.util.WeakHashMap

internal object CssImages {
  private val loaders = HashMap<Int, HybridImageLoaderSpec>()
  private val loaded = HashMap<Int, NativeImage>()
  private val hardwareBacked = HashMap<Int, Boolean>()
  /** Bumped when an index gets another loader: a load that ends after it is dropped. */
  private val generation = HashMap<Int, Int>()
  /** The views whose box waits for an image, drawn again when it arrives. */
  private val waiting = HashMap<Int, WeakHashMap<View, Unit>>()
  private val main = Handler(Looper.getMainLooper())

  fun set(index: Int, loader: HybridImageLoaderSpec?) {
    if (loader != null && loaders[index] === loader) return
    if (loader == null) loaders.remove(index) else loaders[index] = loader
    loaded.remove(index)
    hardwareBacked.remove(index)
    generation[index] = (generation[index] ?: 0) + 1
    if (loader != null) load(index)
  }

  fun setCount(count: Int) {
    for (index in loaders.keys.filter { it >= count }) {
      loaders.remove(index)
      loaded.remove(index)
      hardwareBacked.remove(index)
      generation[index] = (generation[index] ?: 0) + 1
    }
  }

  private fun load(index: Int) {
    val loader = loaders[index] ?: return
    val started = generation[index] ?: 0
    fun done(image: NativeImage?, problem: String?) {
      main.post {
        if ((generation[index] ?: 0) != started) return@post
        if (problem != null) CssPaint.report("image $index of the stylesheet: $problem")
        if (image == null) return@post
        loaded[index] = image
        val views = waiting.remove(index) ?: return@post
        for (view in views.keys) CssPaint.existing(view)?.box?.imagesArrived(view)
      }
    }
    try {
      loader.loadImage()
        .then { image -> done(image as? NativeImage, if (image is NativeImage) null else "isn't a native image") }
        .catch { error -> done(null, "can't be loaded (${error.message}); a new SVG shows after the app is built again") }
    } catch (error: Throwable) {
      done(null, "can't be loaded (${error.message})")
    }
  }

  /** Monotonic generation of loaded image `index`, or `-1` while the image is not loaded yet. */
  fun loadedGeneration(index: Int): Int = if (loaded.containsKey(index)) (generation[index] ?: 0) else -1

  /** Whether loaded image `index` is backed by a `Bitmap.Config.HARDWARE` bitmap (cannot draw on a software `Canvas`). */
  fun isHardwareBacked(index: Int): Boolean {
    if (Build.VERSION.SDK_INT < 26) return false
    val image = loaded[index] ?: return false
    return hardwareBacked.getOrPut(index) {
      val d = image.makeDrawable()
      d is BitmapDrawable && d.bitmap?.config == Bitmap.Config.HARDWARE
    }
  }

  /**
   * A drawable of image `index` (a new instance: each tile sets its own bounds); `null` while it isn't there, and
   * `view`'s box is drawn again when it arrives.
   */
  fun drawable(index: Int, view: View?): Drawable? {
    val image = loaded[index]
    if (image == null) {
      if (view != null) waiting.getOrPut(index) { WeakHashMap() }[view] = Unit
      if (!loaders.containsKey(index)) {
        CssPaint.report("image $index of the stylesheet has no loader: images ship with a .css file the bundler plugin compiles")
      }
      return null
    }
    return image.makeDrawable()
  }

  /**
   * A bitmap of image `index` at `width` × `height` pixels whose alpha is the image's luminance times its alpha
   * (`mask-mode: luminance`, CSS Masking 1 §7.1); `null` while the image isn't there.
   */
  fun luminance(index: Int, width: Int, height: Int, view: View?): Bitmap? {
    if (width <= 0 || height <= 0) return null
    val d = drawable(index, view) ?: return null
    val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
    val hw = if (Build.VERSION.SDK_INT >= 26) (d as? BitmapDrawable)?.bitmap?.takeIf { it.config == Bitmap.Config.HARDWARE } else null
    if (hw != null) {
      val sw = hw.copy(Bitmap.Config.ARGB_8888, false) ?: return null
      try {
        Canvas(bitmap).drawBitmap(sw, null, Rect(0, 0, width, height), null)
      } finally {
        sw.recycle()
      }
    } else {
      d.setBounds(0, 0, width, height)
      d.draw(Canvas(bitmap))
    }
    val pixels = IntArray(width * height)
    bitmap.getPixels(pixels, 0, width, 0, 0, width, height)
    for (i in pixels.indices) {
      val p = pixels[i]
      val a = (p ushr 24) and 0xff
      val l = 0.2125 * ((p shr 16) and 0xff) + 0.7154 * ((p shr 8) and 0xff) + 0.0721 * (p and 0xff)
      // getPixels gives straight colors: luminance × alpha.
      val v = (l * a / 255.0).toInt().coerceIn(0, 255)
      pixels[i] = (v shl 24) or 0x00ffffff
    }
    bitmap.setPixels(pixels, 0, width, 0, 0, width, height)
    return bitmap
  }
}
