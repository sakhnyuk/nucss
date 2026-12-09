package com.nucss.rnlite

import android.util.Log
import com.facebook.react.bridge.UIManager
import com.facebook.react.bridge.UIManagerListener
import com.facebook.react.common.annotations.UnstableReactNativeAPI
import com.facebook.react.fabric.FabricUIManager

/**
 * Req #1: Android View Preallocation patcher (zero MainApplication.kt edits, zero FOUC).
 *
 * When stock React Native Android preallocates a FormsView node during createNode() (before
 * shadowTreeWillCommit) and enableAccumulatedUpdatesInRawPropsAndroid is false, Insert skips
 * emitting UpdatePropsMountItem. This listener runs on the UI thread inside didMountItems()
 * (immediately after Create/Insert mount items and strictly before Choreographer.CALLBACK_TRAVERSAL)
 * and synchronously applies staged visual/text/border-width CSS updates via
 * MountingManager.updatePropsSynchronously() (with fallback to
 * FabricUIManager.synchronouslyUpdateViewOnUIThread()).
 */
@OptIn(UnstableReactNativeAPI::class)
class NucPreallocPatcher(
  private val nativeRuntime: NucRnNativeRuntime,
) : UIManagerListener {

  @Volatile
  private var attachedUiManager: FabricUIManager? = null

  fun start() {
    val fabric = nativeRuntime.resolveFabricUIManager() ?: return
    if (attachedUiManager === fabric) {
      return
    }
    stop()
    fabric.addUIManagerEventListener(this)
    attachedUiManager = fabric
    Log.i(TAG, "[nucss-rn] android: NucPreallocPatcher attached to FabricUIManager")
  }

  fun stop() {
    val prev = attachedUiManager
    attachedUiManager = null
    if (prev != null) {
      try {
        prev.removeUIManagerEventListener(this)
      } catch (_: Throwable) {
        // Ignore teardown races.
      }
    }
  }

  override fun willDispatchViewUpdates(uiManager: UIManager) {}

  override fun willMountItems(uiManager: UIManager) {}

  override fun didMountItems(uiManager: UIManager) {
    // Lock-free atomic fast exit on normal frames (zero JNI allocations).
    if (!nativeRuntime.hasPendingPreallocPatches()) {
      return
    }
    nativeRuntime.drainAndApplyPreallocPatches()
  }

  override fun didDispatchMountItems(uiManager: UIManager) {}

  override fun didScheduleMountItems(uiManager: UIManager) {}

  companion object {
    private const val TAG = "NucssRnLite"
  }
}
