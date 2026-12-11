package com.nucss.rn

import android.util.Log
import com.facebook.react.bridge.UIManager
import com.facebook.react.bridge.UIManagerListener
import com.facebook.react.common.annotations.UnstableReactNativeAPI
import com.facebook.react.fabric.FabricUIManager

/**
 * Android View Preallocation patcher for non-CssView Fabric views (zero MainApplication edits, zero FOUC).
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
    if (!nativeRuntime.hasPendingPreallocPatches()) {
      return
    }
    nativeRuntime.drainAndApplyPreallocPatches()
  }

  override fun didDispatchMountItems(uiManager: UIManager) {}

  override fun didScheduleMountItems(uiManager: UIManager) {}

  companion object {
    private const val TAG = "NucssRn"
  }
}
