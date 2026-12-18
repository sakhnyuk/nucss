package com.rnlitebench

import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import android.view.Choreographer
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import com.facebook.react.ReactPackage
import com.facebook.react.bridge.Arguments
import com.facebook.react.bridge.NativeModule
import com.facebook.react.bridge.Promise
import com.facebook.react.bridge.ReactApplicationContext
import com.facebook.react.bridge.ReactContextBaseJavaModule
import com.facebook.react.bridge.ReactMethod
import com.facebook.react.uimanager.BackgroundStyleApplicator
import com.facebook.react.uimanager.ViewManager
import java.io.File
import kotlin.math.ceil
import kotlin.math.min
import kotlin.math.roundToInt

class NucBench1000Module(reactContext: ReactApplicationContext) :
  ReactContextBaseJavaModule(reactContext) {

  private val mainHandler = Handler(Looper.getMainLooper())
  private var monitoring = false
  private var lastFrameNanos = 0L
  private var targetFps = 60.0
  private val intervalsMs = ArrayList<Double>(2048)

  private val frameCallback = object : Choreographer.FrameCallback {
    override fun doFrame(frameTimeNanos: Long) {
      if (!monitoring) return
      if (lastFrameNanos > 0L && frameTimeNanos > lastFrameNanos) {
        intervalsMs.add((frameTimeNanos - lastFrameNanos) / 1_000_000.0)
      }
      lastFrameNanos = frameTimeNanos
      Choreographer.getInstance().postFrameCallback(this)
    }
  }

  override fun getName(): String = "NucBench1000"

  @ReactMethod
  fun startFrameMonitor() {
    mainHandler.post {
      monitoring = false
      Choreographer.getInstance().removeFrameCallback(frameCallback)
      intervalsMs.clear()
      lastFrameNanos = 0L
      val rate = resolveRefreshRate()
      targetFps = if (rate > 1.0) rate else 60.0
      monitoring = true
      Choreographer.getInstance().postFrameCallback(frameCallback)
    }
  }

  @ReactMethod
  fun stopFrameMonitor(promise: Promise) {
    mainHandler.post {
      monitoring = false
      Choreographer.getInstance().removeFrameCallback(frameCallback)
      val copy = ArrayList(intervalsMs)
      intervalsMs.clear()

      val budgetMs = 1000.0 / targetFps
      val dropThresholdMs = budgetMs * 1.5
      var dropped = 0
      var worstMs = 0.0
      for (dt in copy) {
        if (dt > dropThresholdMs) dropped += 1
        if (dt > worstMs) worstMs = dt
      }
      copy.sort()
      val total = copy.size
      val jankyPct = if (total > 0) (dropped * 100.0) / total else 0.0

      val map = Arguments.createMap().apply {
        putString("source", "choreographer")
        putDouble("targetFps", targetFps)
        putInt("totalFrames", total)
        putInt("droppedFrames", dropped)
        putDouble("jankyPct", jankyPct)
        putDouble("frameP50Ms", quantile(copy, 0.5))
        putDouble("frameP90Ms", quantile(copy, 0.9))
        putDouble("frameP95Ms", percentile(copy, 95.0))
        putDouble("worstFrameMs", worstMs)
      }
      promise.resolve(map)
    }
  }

  @ReactMethod
  fun writeResult(filename: String, contents: String, promise: Promise) {
    try {
      val dir = reactApplicationContext.getExternalFilesDir(null) ?: reactApplicationContext.filesDir
      if (!dir.exists()) {
        dir.mkdirs()
      }
      val safeName = File(filename).name
      val tmpFile = File(dir, "$safeName.tmp")
      val destFile = File(dir, safeName)
      tmpFile.writeText(contents, Charsets.UTF_8)
      if (destFile.exists()) {
        destFile.delete()
      }
      if (!tmpFile.renameTo(destFile)) {
        destFile.writeText(contents, Charsets.UTF_8)
        tmpFile.delete()
      }
      Log.i("NucBench1000", "wrote ${destFile.absolutePath}")
      promise.resolve(destFile.absolutePath)
    } catch (e: Exception) {
      promise.reject("E_WRITE", e.message, e)
    }
  }

  @ReactMethod
  fun logLine(message: String) {
    Log.i("NucBench1000", message)
  }

  // Smoke (src/smoke): what the view hierarchy holds for a React tag. Fabric gives a mounted view
  // the tag as its id; a flattened view has none.
  @ReactMethod
  fun probeView(tag: Double, promise: Promise) {
    mainHandler.post {
      val view = findViewByTag(tag.toInt())
      val map = Arguments.createMap()
      if (view == null) {
        map.putBoolean("mounted", false)
      } else {
        map.putBoolean("mounted", true)
        map.putString("className", view.javaClass.name)
        map.putString("background", view.background?.javaClass?.name ?: "")
        map.putString(
          "foreground",
          if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) view.foreground?.javaClass?.name ?: "" else "",
        )
        map.putDouble("alpha", view.alpha.toDouble())
        val bg = BackgroundStyleApplicator.getBackgroundColor(view)
        map.putString("backgroundColor", if (bg == null) "" else String.format("#%08x", (bg shl 8) or (bg ushr 24)))
        map.putInt("childCount", (view as? ViewGroup)?.childCount ?: 0)
        map.putInt("widthPx", view.width)
        map.putInt("heightPx", view.height)
      }
      promise.resolve(map)
    }
  }

  private var touchDownTime = 0L

  // Smoke (src/smoke): one touch phase on the window at the center of the view with `tag`, as a
  // finger would give it, so React Native's touch handling and `:active` see a real press.
  @ReactMethod
  fun touchView(tag: Double, phase: String, promise: Promise) {
    mainHandler.post {
      val view = findViewByTag(tag.toInt())
      val root = reactApplicationContext.currentActivity?.window?.decorView
      if (view == null || root == null) {
        promise.resolve(false)
        return@post
      }
      val loc = IntArray(2)
      view.getLocationInWindow(loc)
      val x = loc[0] + view.width / 2f
      val y = loc[1] + view.height / 2f
      val now = SystemClock.uptimeMillis()
      val action = if (phase == "down") MotionEvent.ACTION_DOWN else MotionEvent.ACTION_UP
      if (action == MotionEvent.ACTION_DOWN) touchDownTime = now
      val event = MotionEvent.obtain(touchDownTime, now, action, x, y, 0)
      val handled = root.dispatchTouchEvent(event)
      event.recycle()
      promise.resolve(handled)
    }
  }

  private fun findViewByTag(tag: Int): View? {
    if (tag <= 0) return null
    val root = reactApplicationContext.currentActivity?.window?.decorView ?: return null
    return root.findViewById(tag)
  }

  @Suppress("DEPRECATION")
  private fun resolveRefreshRate(): Double {
    val activity = reactApplicationContext.currentActivity
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
      val rate = activity?.display?.refreshRate?.toDouble()
      if (rate != null && rate > 1.0) return rate
    }
    val wm = reactApplicationContext.getSystemService(WindowManager::class.java)
    val rate = wm?.defaultDisplay?.refreshRate?.toDouble()
    return if (rate != null && rate > 1.0) rate else 60.0
  }

  private fun quantile(sorted: List<Double>, p: Double): Double {
    if (sorted.isEmpty()) return 0.0
    val clamped = p.coerceIn(0.0, 1.0)
    val idx = min(sorted.size - 1, ((sorted.size - 1) * clamped).roundToInt())
    return sorted[idx]
  }

  private fun percentile(sorted: List<Double>, p: Double): Double {
    if (sorted.isEmpty()) return 0.0
    val raw = ceil((p / 100.0) * sorted.size).toInt()
    val idx = min(sorted.size - 1, if (raw > 0) raw - 1 else 0)
    return sorted[idx]
  }
}

class NucBench1000Package : ReactPackage {
  override fun createNativeModules(reactContext: ReactApplicationContext): List<NativeModule> =
    listOfNotNull(NucBench1000Module(reactContext), smokePixels(reactContext))

  override fun createViewManagers(reactContext: ReactApplicationContext): List<ViewManager<*, *>> =
    emptyList()
}
