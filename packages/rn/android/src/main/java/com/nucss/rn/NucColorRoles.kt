package com.nucss.rn

import android.app.Activity
import android.content.ComponentCallbacks
import android.content.Context
import android.content.res.Configuration
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.view.View
import android.view.ViewTreeObserver
import android.view.WindowInsets
import com.facebook.react.bridge.LifecycleEventListener
import com.facebook.react.bridge.ReactApplicationContext
import com.facebook.react.bridge.UiThreadUtil
import com.nucss.paint.Colors
import com.nucss.paint.CssPaint
import java.lang.ref.WeakReference
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import kotlin.math.max

/**
 * Resolves Android Material 3 Color Roles (`0..=25` matching `crates/css-schema/src/style.rs` &
 * `com.nucss.paint.MaterialRoles`) using the shared `com.nucss.paint.Colors` engine, and coalesces
 * configuration-change trait refreshes so `Colors.invalidate()` + `CssPaint.traitsChanged()` run
 * strictly once per configuration change.
 */
internal object NucColorRoles {
  private val mainHandler = Handler(Looper.getMainLooper())
  private val activeObservers = AtomicInteger(0)
  private val traitsCoalescer = ConfigTraitsCoalescer(
    postFlush = { mainHandler.post(it) },
    cancelFlush = { mainHandler.removeCallbacks(it) },
    onFlush = { CssPaint.traitsChanged() },
  )

  fun resolveRoles(context: Context, dark: Boolean): IntArray {
    val appCtx = context.applicationContext ?: context
    return Colors.traits(appCtx, dark).roles
  }

  fun onObserverStarted() {
    activeObservers.incrementAndGet()
  }

  fun onObserverStopped() {
    activeObservers.updateAndGet { if (it > 0) it - 1 else 0 }
  }

  fun onObserverConfigurationChanged(newConfig: Configuration) {
    traitsCoalescer.onObserverConfigChanged(newConfig.uiMode and Configuration.UI_MODE_NIGHT_MASK)
  }

  fun onViewConfigurationChanged(newConfig: Configuration) {
    traitsCoalescer.onViewConfigChanged(
      uiModeNightMask = newConfig.uiMode and Configuration.UI_MODE_NIGHT_MASK,
      observerActive = activeObservers.get() > 0,
    )
  }
}

/**
 * Observes Android configuration changes (dynamic Material 3 color roles + `CssPaint.traitsChanged`)
 * and WindowInsets (non-destructively via `decorView.rootWindowInsets`) with `WeakReference`s and
 * float deduplication.
 */
internal class NucAndroidEnvironmentObserver(
  private val reactContext: ReactApplicationContext,
  private val onColorRoles: (dark: Boolean, roles: IntArray) -> Unit,
  private val onSafeAreaInsets: (top: Float, right: Float, bottom: Float, left: Float) -> Unit,
) : LifecycleEventListener, ComponentCallbacks {

  private val started = AtomicBoolean(false)

  private var decorViewRef: WeakReference<View>? = null
  private var globalLayoutListener: ViewTreeObserver.OnGlobalLayoutListener? = null

  private var hasInsets = false
  private var lastTop = 0f
  private var lastRight = 0f
  private var lastBottom = 0f
  private var lastLeft = 0f

  fun start() {
    if (!started.compareAndSet(false, true)) {
      syncColorRoles()
      UiThreadUtil.runOnUiThread { attachToCurrentActivity() }
      return
    }
    NucColorRoles.onObserverStarted()
    syncColorRoles()
    try {
      reactContext.applicationContext.registerComponentCallbacks(this)
    } catch (_: Throwable) {
      // Ignore if applicationContext is unavailable in headless environments.
    }
    reactContext.addLifecycleEventListener(this)
    UiThreadUtil.runOnUiThread { attachToCurrentActivity() }
  }

  fun stop() {
    if (!started.compareAndSet(true, false)) return
    NucColorRoles.onObserverStopped()
    try {
      reactContext.applicationContext.unregisterComponentCallbacks(this)
    } catch (_: Throwable) {
      // Ignore unregister errors.
    }
    try {
      reactContext.removeLifecycleEventListener(this)
    } catch (_: Throwable) {
      // Ignore lifecycle listener removal errors.
    }
    UiThreadUtil.runOnUiThread { detachDecorObserver() }
  }

  private fun syncColorRoles() {
    if (!started.get()) return
    val ctx = reactContext.applicationContext ?: reactContext
    try {
      onColorRoles(false, NucColorRoles.resolveRoles(ctx, dark = false))
      onColorRoles(true, NucColorRoles.resolveRoles(ctx, dark = true))
    } catch (_: Throwable) {
      // Ignore transient resource resolution failures during teardown.
    }
  }

  private fun attachToCurrentActivity() {
    if (!started.get()) return
    val activity: Activity = reactContext.currentActivity ?: return
    val decorView = activity.window?.decorView ?: return

    if (decorViewRef?.get() !== decorView) {
      detachDecorObserver()
      val weakDecor = WeakReference(decorView)
      val listener = ViewTreeObserver.OnGlobalLayoutListener {
        val v = weakDecor.get()
        if (v != null && started.get()) {
          readAndPushSafeArea(v)
        }
      }
      decorViewRef = weakDecor
      globalLayoutListener = listener
      decorView.viewTreeObserver.addOnGlobalLayoutListener(listener)
    }
    readAndPushSafeArea(decorView)
  }

  private fun detachDecorObserver() {
    val decorView = decorViewRef?.get()
    val listener = globalLayoutListener
    if (decorView != null && listener != null) {
      val vto = decorView.viewTreeObserver
      if (vto.isAlive) {
        vto.removeOnGlobalLayoutListener(listener)
      }
    }
    decorViewRef = null
    globalLayoutListener = null
  }

  private fun readAndPushSafeArea(decorView: View) {
    val insets = decorView.rootWindowInsets ?: return
    val density = decorView.resources.displayMetrics.density
    if (density <= 0f) return

    val topPx: Int
    val rightPx: Int
    val bottomPx: Int
    val leftPx: Int

    if (Build.VERSION.SDK_INT >= 30) {
      val sys = insets.getInsets(
        WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout(),
      )
      topPx = sys.top
      rightPx = sys.right
      bottomPx = sys.bottom
      leftPx = sys.left
    } else if (Build.VERSION.SDK_INT >= 28) {
      @Suppress("DEPRECATION")
      val cutout = insets.displayCutout
      @Suppress("DEPRECATION")
      topPx = max(insets.systemWindowInsetTop, cutout?.safeInsetTop ?: 0)
      @Suppress("DEPRECATION")
      rightPx = max(insets.systemWindowInsetRight, cutout?.safeInsetRight ?: 0)
      @Suppress("DEPRECATION")
      bottomPx = max(insets.systemWindowInsetBottom, cutout?.safeInsetBottom ?: 0)
      @Suppress("DEPRECATION")
      leftPx = max(insets.systemWindowInsetLeft, cutout?.safeInsetLeft ?: 0)
    } else {
      @Suppress("DEPRECATION")
      topPx = insets.systemWindowInsetTop
      @Suppress("DEPRECATION")
      rightPx = insets.systemWindowInsetRight
      @Suppress("DEPRECATION")
      bottomPx = insets.systemWindowInsetBottom
      @Suppress("DEPRECATION")
      leftPx = insets.systemWindowInsetLeft
    }

    val top = topPx / density
    val right = rightPx / density
    val bottom = bottomPx / density
    val left = leftPx / density

    if (hasInsets && top == lastTop && right == lastRight &&
      bottom == lastBottom && left == lastLeft
    ) {
      return
    }
    hasInsets = true
    lastTop = top
    lastRight = right
    lastBottom = bottom
    lastLeft = left
    onSafeAreaInsets(top, right, bottom, left)
  }

  override fun onHostResume() {
    syncColorRoles()
    UiThreadUtil.runOnUiThread { attachToCurrentActivity() }
  }

  override fun onHostPause() {
    // Keep observer attached while paused; cleaned up on destroy/uninstall.
  }

  override fun onHostDestroy() {
    detachDecorObserver()
  }

  override fun onConfigurationChanged(newConfig: Configuration) {
    val run = {
      NucColorRoles.onObserverConfigurationChanged(newConfig)
      syncColorRoles()
      val decorView = decorViewRef?.get()
      if (decorView != null && started.get()) {
        readAndPushSafeArea(decorView)
      } else {
        attachToCurrentActivity()
      }
    }
    if (UiThreadUtil.isOnUiThread()) {
      run()
    } else {
      UiThreadUtil.runOnUiThread(run)
    }
  }

  @Suppress("OVERRIDE_DEPRECATION")
  override fun onLowMemory() {
    // No caches to clear.
  }
}
