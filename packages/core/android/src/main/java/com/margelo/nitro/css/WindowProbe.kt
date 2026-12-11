package com.margelo.nitro.css

import android.content.ComponentCallbacks2
import android.content.res.Configuration
import android.view.View
import androidx.fragment.app.FragmentActivity
import com.margelo.nitro.renderer.ActivityAttachment
import com.margelo.nitro.renderer.AndroidHost
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import com.nucss.paint.ConicRepeatShader
import com.nucss.paint.CssPaint
import com.nucss.paint.DropShadowCache
import com.nucss.paint.GradientCache
import com.nucss.paint.MaskBitmapCache
import com.nucss.paint.ShadowMaskCache

/**
 * Tells the engine the window's size, its safe area (system bars and display cutout:
 * `env(safe-area-inset-*)`) and the user's font scale (`rem`), and again whenever they change
 * (rotation, multi-window, the font size setting). One per window: the activity's decor view. The
 * logic of `ios/HybridStateTracker.swift`'s `WindowProbe`.
 *
 * It only listens: a layout listener on the decor view (insets arrive with a layout), the
 * application's configuration callbacks and NitroUI's Activity attachments; NitroUI's own inset listeners stay as
 * they are.
 */
internal class WindowProbe private constructor(private val decor: View) :
  View.OnLayoutChangeListener, ComponentCallbacks2 {
  private var last = FloatArray(0)

  companion object {
    private val probes = ArrayList<WindowProbe>()

    /**
     * NitroUI recreates its Activity on a configuration change the app doesn't handle itself (a night mode switch:
     * the system's, or `Appearance.setColorScheme`'s, which is AppCompat's and the Activity's alone), and moves its
     * views to the new one. The probe follows the new window, and the painted views are resolved again for the new
     * Activity's configuration: the old window's probe went with its decor view, and the application's callbacks
     * may never hear of the change.
     */
    private object Activities : ActivityAttachment {
      override fun onActivityAttached(activity: FragmentActivity) {
        val decor = activity.window.decorView
        decor.post {
          attach(decor)
          CssPaint.traitsChanged()
          NucNative.valuesChanged()
        }
      }

      override fun onActivityDetached() {}
    }

    /** Starts observing the window [view] is in; a view not attached yet is looked at again. */
    fun attach(view: View) {
      // Again after every reload of the app (NitroUI forgets its attachments then); kept once.
      AndroidHost.register(Activities)
      if (!view.isAttachedToWindow) {
        view.post { if (view.isAttachedToWindow) attach(view) }
        return
      }
      val decor = view.rootView
      if (probes.any { it.decor === decor }) return
      val probe = WindowProbe(decor)
      probes.add(probe)
      decor.addOnLayoutChangeListener(probe)
      decor.context.applicationContext.registerComponentCallbacks(probe)
      decor.addOnAttachStateChangeListener(
        object : View.OnAttachStateChangeListener {
          override fun onViewAttachedToWindow(v: View) {}

          override fun onViewDetachedFromWindow(v: View) {
            decor.removeOnLayoutChangeListener(probe)
            decor.context.applicationContext.unregisterComponentCallbacks(probe)
            probes.remove(probe)
          }
        },
      )
      probe.report()
    }
  }

  override fun onLayoutChange(
    v: View,
    left: Int,
    top: Int,
    right: Int,
    bottom: Int,
    oldLeft: Int,
    oldTop: Int,
    oldRight: Int,
    oldBottom: Int,
  ) = report()

  override fun onConfigurationChanged(newConfig: Configuration) {
    decor.post {
      report()
      // Colors are resolved for a scheme on Android (Colors.kt): painted views resolve them again, and the values JS
      // read may differ (new dynamic colors).
      CssPaint.traitsChanged()
      NucNative.valuesChanged()
    }
  }

  @Suppress("DEPRECATION")
  override fun onTrimMemory(level: Int) {
    if (
      level >= ComponentCallbacks2.TRIM_MEMORY_UI_HIDDEN ||
      level == ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW ||
      level == ComponentCallbacks2.TRIM_MEMORY_RUNNING_CRITICAL
    ) {
      clearCaches()
    }
  }

  @Deprecated("Deprecated in Java")
  override fun onLowMemory() = clearCaches()

  private fun clearCaches() {
    ShadowMaskCache.clear()
    GradientCache.clear()
    MaskBitmapCache.clear()
    DropShadowCache.clear()
    ConicRepeatShader.clear()
  }

  fun report() {
    // A window being taken down (its activity made again) has no insets any more: what it would report is not the
    // app's window. Its configuration callback can still run (posted) after it was detached.
    if (!decor.isAttachedToWindow) return
    if (decor.width == 0 || decor.height == 0) return
    val density = decor.resources.displayMetrics.density
    val insets =
      ViewCompat.getRootWindowInsets(decor)
        ?.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
    // `rem` follows the user's font scale: 16 dp at the default setting.
    val textScale = decor.resources.configuration.fontScale
    val values =
      floatArrayOf(
        decor.width / density,
        decor.height / density,
        textScale,
        (insets?.top ?: 0) / density,
        (insets?.right ?: 0) / density,
        (insets?.bottom ?: 0) / density,
        (insets?.left ?: 0) / density,
      )
    if (values.contentEquals(last)) return
    last = values
    NucNative.setWindow(values[0], values[1], values[2], values[3], values[4], values[5], values[6])
  }
}
