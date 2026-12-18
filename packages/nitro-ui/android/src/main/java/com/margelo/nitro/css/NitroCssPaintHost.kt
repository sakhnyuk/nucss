package com.margelo.nitro.css

import android.content.Context
import android.view.View
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import com.margelo.nitro.renderer.AndroidHost
import com.margelo.nitro.renderer.ViewState
import com.nucss.paint.CssPaintHost
import com.nucss.paint.CssPaintHostAdapter
import com.nucss.paint.ViewPaint

/** Connects the platform-independent `com.nucss.paint` / `com.nucss.motion` layers to NitroUI's Android runtime. */
internal object NitroCssPaintHost {
  @Volatile private var installed = false

  fun install() {
    if (installed) return
    installed = true
    CssPaintHost.adapter = NitroAdapter
  }

  private object NitroAdapter : CssPaintHostAdapter {
    override val appContext: Context?
      get() = runCatching { AndroidHost.context.applicationContext }.getOrNull()

    override fun clipsToBounds(view: View): Boolean =
      (view.tag as? ViewState)?.clipsToBounds == true

    override fun hasHostViewState(view: View): Boolean = view.tag is ViewState

    override fun hasHostBorder(view: View): Boolean {
      val state = view.tag as? ViewState ?: return false
      return (state.borderWidth ?: 0.0) > 0.0 ||
        (state.borderColor != null && (ViewState.colorToArgb(state.borderColor!!) ushr 24) != 0)
    }

    override fun onPaintSynced(view: View, paint: ViewPaint) {
      PaintBridge.sync(view, paint)
    }

    override fun onCssHiddenChanged(view: View, hidden: Boolean) {
      Accessibility.setCssHidden(view, hidden)
    }

    override fun onHitBlockChanged(view: View, blocked: Boolean): Boolean {
      InteractionLock.set(view, InteractionLock.CSS_HIT, blocked)
      return true
    }

    override fun onFontsChanged() {
      NucNative.fontsChanged()
    }

    override fun onMotionTick(now: Double) {
      NucNative.motionTick(now)
    }

    override fun onAppShown() {
      MotionBridge.appShown()
    }

    override fun observeLifecycle(
      beforeAttach: () -> Unit,
      onStart: () -> Unit,
      onStop: () -> Unit,
      onDestroy: () -> Unit,
    ): Boolean {
      val host =
        try {
          AndroidHost.activity
        } catch (_: IllegalStateException) {
          return false
        }
      beforeAttach()
      host.lifecycle.addObserver(
        LifecycleEventObserver { _, event ->
          when (event) {
            Lifecycle.Event.ON_START -> onStart()
            Lifecycle.Event.ON_STOP -> onStop()
            Lifecycle.Event.ON_DESTROY -> onDestroy()
            else -> {}
          }
        },
      )
      return true
    }
  }
}
