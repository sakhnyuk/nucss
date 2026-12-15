package com.nucss.rn

import android.content.Context
import android.os.Build
import android.view.View
import com.facebook.react.bridge.LifecycleEventListener
import com.facebook.react.bridge.ReactApplicationContext
import com.facebook.react.common.LifecycleState
import com.nucss.paint.CssPaintHost
import com.nucss.paint.CssPaintHostAdapter
import com.nucss.paint.MixBlendModeHost
import com.nucss.paint.ViewPaint
import java.lang.ref.WeakReference

/**
 * Connects the NitroUI-free `com.nucss.paint` and `com.nucss.motion` layers to React Native Fabric
 * on Android without depending on `androidx.lifecycle`.
 */
internal object NucRnPaintHost {
  @Volatile private var reactContextRef: WeakReference<ReactApplicationContext>? = null
  @Volatile private var cachedAppContext: Context? = null

  private var activeLifecycleListener: LifecycleEventListener? = null
  private var activeLifecycleOnDestroy: (() -> Unit)? = null
  private var activeLifecycleContextRef: WeakReference<ReactApplicationContext>? = null

  fun install(reactContext: ReactApplicationContext) {
    val previous = reactContextRef?.get()
    if (previous !== reactContext && activeLifecycleListener != null) {
      detachLifecycleListener(notifyDestroy = true)
    }
    reactContextRef = WeakReference(reactContext)
    cachedAppContext = reactContext.applicationContext ?: reactContext
    CssPaintHost.adapter = RnAdapter
  }

  fun uninstall(reactContext: ReactApplicationContext) {
    if (reactContextRef?.get() !== reactContext) {
      return
    }
    detachLifecycleListener(notifyDestroy = true)
    reactContextRef = null
  }

  private fun detachLifecycleListener(notifyDestroy: Boolean) {
    val listener = activeLifecycleListener
    val onDestroy = activeLifecycleOnDestroy
    val ctx = activeLifecycleContextRef?.get()
    activeLifecycleListener = null
    activeLifecycleOnDestroy = null
    activeLifecycleContextRef = null
    if (listener != null && ctx != null) {
      try {
        ctx.removeLifecycleEventListener(listener)
      } catch (_: Throwable) {
        // Ignore teardown races.
      }
    }
    if (notifyDestroy) {
      onDestroy?.invoke()
    }
  }

  private object RnAdapter : CssPaintHostAdapter, MixBlendModeHost {
    override val appContext: Context?
      get() = cachedAppContext ?: reactContextRef?.get()?.applicationContext

    override fun clipsToBounds(view: View): Boolean {
      val cssView = view as? CssViewGroup ?: return false
      return shouldReportPlatformClipsToBounds(cssView.hasCssPaint, cssView.inlineClipsContent)
    }

    override fun setPaintMixBlendMode(view: View, code: Int?): Boolean {
      if (view !is CssViewGroup || Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return false
      val manager = view.ownerManager ?: return false
      val mode = if (code == null) null else CssInlinePropsState.mixBlendModeCodeToString(code) ?: return false
      manager.applyPaintMixBlendMode(view, mode)
      return true
    }

    override fun onPaintSynced(view: View, paint: ViewPaint) {
      val cssView = view as? CssViewGroup ?: return
      val box = paint.box
      if (box != null) {
        val clips = box.clipsContent
        if (clips != null) {
          cssView.setCssClipsContent(clips)
        } else if (!cssView.hasCssPaint) {
          cssView.setCssClipsContent(false)
        }
        box.synced()
      } else {
        cssView.setCssClipsContent(false)
      }
    }

    override fun onCssHiddenChanged(view: View, hidden: Boolean) {
      if (view is CssViewGroup) {
        view.setCssHiddenForAccessibility(hidden)
      }
    }

    override fun observeLifecycle(
      beforeAttach: () -> Unit,
      onStart: () -> Unit,
      onStop: () -> Unit,
      onDestroy: () -> Unit,
    ): Boolean {
      val ctx = reactContextRef?.get() ?: return false
      // Detach any prior listener without invoking its `onDestroy`, because `MotionLifecycleGate`
      // has already marked `watching = true` for this replacement attachment.
      detachLifecycleListener(notifyDestroy = false)
      val relay = RnLifecycleRelay(
        alreadyResumed = ctx.lifecycleState == LifecycleState.RESUMED,
        beforeAttach = beforeAttach,
        onStart = onStart,
        onStop = onStop,
      )
      val listener =
        object : LifecycleEventListener {
          override fun onHostResume() {
            relay.onHostResume()
          }

          override fun onHostPause() {
            relay.onHostPause()
          }

          override fun onHostDestroy() {
            relay.onHostDestroy()
            val shouldNotifyDestroy = activeLifecycleListener === this
            if (shouldNotifyDestroy) {
              activeLifecycleListener = null
              activeLifecycleOnDestroy = null
              activeLifecycleContextRef = null
            }
            try {
              ctx.removeLifecycleEventListener(this)
            } catch (_: Throwable) {
              // Ignore teardown races.
            }
            if (shouldNotifyDestroy) {
              onDestroy()
            }
          }
        }
      activeLifecycleListener = listener
      activeLifecycleOnDestroy = onDestroy
      activeLifecycleContextRef = WeakReference(ctx)
      // `ReactContext.addLifecycleEventListener` posts `onHostResume()` asynchronously when
      // already `RESUMED`; `RnLifecycleRelay` calls `onStart()` synchronously so a previously
      // paused schedule resumes immediately, and absorbs that duplicate async resume callback.
      ctx.addLifecycleEventListener(listener)
      return true
    }
  }
}
