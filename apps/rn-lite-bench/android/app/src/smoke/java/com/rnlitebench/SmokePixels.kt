package com.rnlitebench

import android.graphics.Bitmap
import android.graphics.Rect
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.view.PixelCopy
import android.view.View
import com.facebook.react.bridge.Arguments
import com.facebook.react.bridge.NativeModule
import com.facebook.react.bridge.Promise
import com.facebook.react.bridge.ReactApplicationContext
import com.facebook.react.bridge.ReactContextBaseJavaModule
import com.facebook.react.bridge.ReactMethod
import com.facebook.react.bridge.ReadableArray
import java.io.File

internal fun smokePixels(context: ReactApplicationContext): NativeModule = SmokePixels(context)

internal class SmokePixels(context: ReactApplicationContext) : ReactContextBaseJavaModule(context) {
  private val main = Handler(Looper.getMainLooper())
  private var last: Bitmap? = null

  override fun getName() = "SmokePixels"

  // One capture includes the revision stamp and all updated/fresh pairs. Measured
  // native coordinates already include density, root offsets and pixel rounding.
  @ReactMethod
  fun capture(stampTag: Double, tags: ReadableArray, promise: Promise) {
    main.post {
      try {
        check(Build.VERSION.SDK_INT >= 26) { "PixelCopy of a window needs API 26" }
        val window = checkNotNull(reactApplicationContext.currentActivity?.window)
        val root = window.decorView
        fun bounds(tag: Int): Rect {
          val view = checkNotNull(root.findViewById<View>(tag)) { "Missing smoke view $tag" }
          val visible = Rect()
          check(view.getLocalVisibleRect(visible) && visible == Rect(0, 0, view.width, view.height)) {
            "Clipped smoke view $tag: $visible"
          }
          val xy = IntArray(2)
          view.getLocationInWindow(xy)
          return Rect(xy[0], xy[1], xy[0] + view.width, xy[1] + view.height)
        }

        val stamp = bounds(stampTag.toInt())
        val area = Rect(stamp)
        require(tags.size() > 0 && tags.size() % 2 == 0)
        val pairs = (0 until tags.size() step 2).map { i ->
          val box = bounds(tags.getInt(i))
          val marker = bounds(tags.getInt(i + 1))
          check(box.contains(marker)) { "Marker $marker outside $box" }
          area.union(box)
          box to marker
        }
        check(Rect(0, 0, root.width, root.height).contains(area)) { "Outside window: $area" }
        val bitmap = Bitmap.createBitmap(area.width(), area.height(), Bitmap.Config.ARGB_8888)
        PixelCopy.request(window, Rect(area), bitmap, { result ->
          try {
            check(result == PixelCopy.SUCCESS) { "PixelCopy failed: $result" }
            fun rgb(x: Int, y: Int) = bitmap.getPixel(x - area.left, y - area.top) and 0xffffff
            val rows = Arguments.createArray()
            for ((box, marker) in pairs) {
              val pixels = Arguments.createArray()
              for (x in box.left until box.right) pixels.pushInt(rgb(x, box.centerY()))
              rows.pushMap(Arguments.createMap().apply {
                putInt("x", box.left)
                putInt("y", box.top)
                putInt("width", box.width())
                putInt("height", box.height())
                putInt("leftInset", marker.left - box.left)
                putInt("rightInset", box.right - marker.right)
                putArray("pixels", pixels)
              })
            }
            last?.recycle()
            last = bitmap
            promise.resolve(Arguments.createMap().apply {
              putInt("stamp", rgb(stamp.centerX(), stamp.centerY()))
              putArray("samples", rows)
            })
          } catch (error: Exception) {
            promise.reject("E_READ", error)
          }
        }, main)
      } catch (error: Exception) {
        promise.reject("E_CAPTURE", error)
      }
    }
  }

  @ReactMethod
  fun saveFailure(name: String, promise: Promise) {
    main.post {
      try {
        val file = File(reactApplicationContext.getExternalFilesDir(null), File(name).name + ".png")
        val frame = checkNotNull(last)
        file.outputStream().use { check(frame.compress(Bitmap.CompressFormat.PNG, 100, it)) }
        promise.resolve(file.absolutePath)
      } catch (error: Exception) {
        promise.reject("E_SAVE", error)
      }
    }
  }
}
