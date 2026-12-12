package com.nucss.rn

import android.os.Handler
import android.os.Looper
import com.facebook.jni.HybridData
import com.facebook.proguard.annotations.DoNotStrip
import com.facebook.react.R
import com.facebook.react.bridge.ReactApplicationContext
import com.facebook.react.bridge.ReadableMap
import com.facebook.react.bridge.ReadableNativeMap
import com.facebook.react.bridge.UiThreadUtil
import com.facebook.react.common.annotations.FrameworkAPI
import com.facebook.react.fabric.FabricUIManager
import com.facebook.react.turbomodule.core.CallInvokerHolderImpl
import com.facebook.react.turbomodule.core.interfaces.BindingsInstallerHolder
import com.facebook.react.uimanager.StateWrapper
import com.facebook.react.uimanager.UIManagerHelper
import com.facebook.react.uimanager.common.UIManagerType
import com.facebook.soloader.SoLoader
import java.lang.reflect.Method
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference

@DoNotStrip
class NucRnNativeRuntime(private val reactContext: ReactApplicationContext) {

  @DoNotStrip
  @Suppress("unused")
  private val mHybridData: HybridData = initHybrid()

  @Volatile
  private var cachedFabricUIManager: FabricUIManager? = null

  @Volatile
  private var cachedMountingManager: Any? = null

  @Volatile
  private var cachedUpdatePropsSyncMethod: Method? = null

  @Volatile
  private var mountingManagerLookupDone: Boolean = false

  // Lock-free mirror of NucRnRegistry::sheetWatchedStates() updated when registerStyles runs.
  private val watchedStatesMask = AtomicInteger(0)

  private val environmentObserver = NucAndroidEnvironmentObserver(
    reactContext = reactContext,
    onColorRoles = { dark, roles -> nativeSetColorRoles(dark, roles) },
    onSafeAreaInsets = { top, right, bottom, left -> nativeSetSafeAreaInsets(top, right, bottom, left) },
  )

  private val motionDriver = NucChoreographerDriver(reactContext) {
    nativeOnMotionFrame()
  }

  @OptIn(FrameworkAPI::class)
  private fun attachCallInvokerAndEnvironment() {
    try {
      val holder = reactContext.jsCallInvokerHolder as? CallInvokerHolderImpl
      if (holder != null) {
        nativeSetCallInvoker(holder)
      }
    } catch (_: Throwable) {
      // Ignore if jsCallInvokerHolder is unavailable in headless/test contexts.
    }
    environmentObserver.start()
    motionDriver.start()
  }

  fun isActiveStateWatched(): Boolean = (watchedStatesMask.get() and STATE_ACTIVE) != 0

  fun isFocusStateWatched(): Boolean =
    (watchedStatesMask.get() and (STATE_FOCUS or STATE_FOCUS_WITHIN)) != 0

  fun isHoverStateWatched(): Boolean = (watchedStatesMask.get() and STATE_HOVER) != 0

  @DoNotStrip
  @Suppress("unused")
  fun updateWatchedStatesFromNative(mask: Int) {
    watchedStatesMask.set(mask)
  }

  fun resolveFabricUIManager(): FabricUIManager? {
    cachedFabricUIManager?.let { return it }
    val uiManager =
      UIManagerHelper.getUIManager(reactContext, UIManagerType.FABRIC) as? FabricUIManager
    if (uiManager != null) {
      cachedFabricUIManager = uiManager
    }
    return uiManager
  }

  fun createBindingsInstaller(): BindingsInstallerHolder {
    attachCallInvokerAndEnvironment()
    val fabric = resolveFabricUIManager()
    return getBindingsInstallerCxx(fabric)
  }

  @Suppress("DEPRECATION")
  fun ensureInstalled(): Boolean {
    attachCallInvokerAndEnvironment()
    val fabric = resolveFabricUIManager() ?: return false
    val jsCtx = reactContext.javaScriptContextHolder?.get() ?: 0L
    return nativeInstallWithRuntime(fabric, jsCtx)
  }

  fun hasPendingPreallocPatches(): Boolean = nativeHasPendingPreallocPatches()

  fun drainAndApplyPreallocPatches() {
    nativeDrainPreallocPatches()
  }

  fun setActiveTags(surfaceId: Int, tags: IntArray) {
    nativeSetActiveTags(surfaceId, tags)
  }

  fun clearActiveSurface(surfaceId: Int) {
    nativeClearActiveSurface(surfaceId)
  }

  fun setFocusedNode(surfaceId: Int, oldTag: Int, newTag: Int) {
    nativeSetFocusedNode(surfaceId, oldTag, newTag)
  }

  fun setHoverTags(surfaceId: Int, tags: IntArray) {
    nativeSetHoverTags(surfaceId, tags)
  }

  fun clearHoverSurface(surfaceId: Int) {
    nativeClearHoverSurface(surfaceId)
  }

  fun uninstall() {
    motionDriver.dispose()
    environmentObserver.stop()
    nativeUninstall()
    cachedFabricUIManager = null
    cachedMountingManager = null
    cachedUpdatePropsSyncMethod = null
    mountingManagerLookupDone = false
  }

  private fun resolveDirectUpdateProps(fabric: FabricUIManager): Pair<Any, Method>? {
    if (mountingManagerLookupDone) {
      val mm = cachedMountingManager
      val m = cachedUpdatePropsSyncMethod
      return if (mm != null && m != null) Pair(mm, m) else null
    }
    var mm: Any? = null
    var method: Method? = null
    try {
      val field =
        FabricUIManager::class.java.declaredFields.firstOrNull { f ->
          f.name == "mMountingManager" || f.type.name.endsWith(".MountingManager")
        }
      if (field != null) {
        field.isAccessible = true
        mm = field.get(fabric)
        if (mm != null) {
          val m =
            mm.javaClass.getMethod(
              "updatePropsSynchronously",
              Int::class.javaPrimitiveType,
              ReadableMap::class.java,
            )
          m.isAccessible = true
          method = m
        }
      }
    } catch (_: Throwable) {
      mm = null
      method = null
    }
    cachedMountingManager = mm
    cachedUpdatePropsSyncMethod = method
    mountingManagerLookupDone = true
    return if (mm != null && method != null) Pair(mm, method) else null
  }

  @DoNotStrip
  @Suppress("unused")
  fun applyPreallocBatchFromNative(tags: IntArray, props: ReadableNativeMap): IntArray? {
    if (tags.isEmpty()) {
      return null
    }
    val fabric = resolveFabricUIManager() ?: return IntArray(tags.size) { it }
    val direct = resolveDirectUpdateProps(fabric)
    var unresolved: IntArray? = null
    var unresolvedCount = 0
    for (i in tags.indices) {
      val tag = tags[i]
      val exists = try {
        fabric.resolveView(tag) != null
      } catch (_: Throwable) {
        false
      }
      if (!exists) {
        if (unresolved == null) {
          unresolved = IntArray(tags.size - i)
        }
        unresolved[unresolvedCount++] = i
        continue
      }
      try {
        if (direct != null) {
          direct.second.invoke(direct.first, tag, props)
        } else {
          fabric.synchronouslyUpdateViewOnUIThread(tag, props)
        }
      } catch (_: Throwable) {
        // View may have been unmounted concurrently.
      }
    }
    if (unresolved == null) {
      return null
    }
    return if (unresolvedCount == unresolved.size) unresolved else unresolved.copyOf(unresolvedCount)
  }

  @DoNotStrip
  @Suppress("unused")
  fun scheduleMotionFromNative(mode: Int, delayMs: Double, seq: Long) {
    motionDriver.schedule(mode, delayMs, seq)
  }

  @DoNotStrip
  @Suppress("unused")
  fun applyMotionVisualPatchFromNative(tag: Int, props: ReadableNativeMap): Boolean {
    val fabric = resolveFabricUIManager() ?: return false
    val direct = resolveDirectUpdateProps(fabric) ?: return false
    val exists = try {
      fabric.resolveView(tag) != null
    } catch (_: Throwable) {
      false
    }
    if (!exists) {
      return false
    }
    return try {
      direct.second.invoke(direct.first, tag, props)
      true
    } catch (_: Throwable) {
      false
    }
  }

  @DoNotStrip
  @Suppress("unused")
  fun inspectNativeId(surfaceId: Int, tag: Int): String? {
    val fabric = resolveFabricUIManager() ?: return null
    val readOnUi = {
      try {
        val view = fabric.resolveView(tag)
        view?.getTag(R.id.view_tag_native_id) as? String
      } catch (_: Throwable) {
        null
      }
    }
    if (UiThreadUtil.isOnUiThread()) {
      return readOnUi()
    }
    val ref = AtomicReference<String?>(null)
    val latch = CountDownLatch(1)
    UiThreadUtil.runOnUiThread {
      try {
        ref.set(readOnUi())
      } finally {
        latch.countDown()
      }
    }
    latch.await(250, TimeUnit.MILLISECONDS)
    return ref.get()
  }

  private external fun initHybrid(): HybridData
  private external fun getBindingsInstallerCxx(
    fabricUIManager: FabricUIManager?,
  ): BindingsInstallerHolder
  private external fun nativeInstallWithRuntime(
    fabricUIManager: FabricUIManager,
    jsContextPtr: Long,
  ): Boolean
  private external fun nativeHasPendingPreallocPatches(): Boolean
  private external fun nativeDrainPreallocPatches()
  private external fun nativeSetActiveTags(surfaceId: Int, tags: IntArray)
  private external fun nativeClearActiveSurface(surfaceId: Int)
  private external fun nativeSetFocusedNode(surfaceId: Int, oldTag: Int, newTag: Int)
  private external fun nativeSetHoverTags(surfaceId: Int, tags: IntArray)
  private external fun nativeClearHoverSurface(surfaceId: Int)
  private external fun nativeUninstall()
  @OptIn(FrameworkAPI::class)
  private external fun nativeSetCallInvoker(callInvokerHolder: CallInvokerHolderImpl?)
  private external fun nativeSetColorRoles(dark: Boolean, roles: IntArray)
  private external fun nativeSetSafeAreaInsets(top: Float, right: Float, bottom: Float, left: Float)
  private external fun nativeOnMotionFrame()

  companion object {
    // Mirrors NucRnStateBits in crates/nucss-rn/include/nucss_rn.h.
    private const val STATE_ACTIVE = 1 shl 0
    private const val STATE_FOCUS = 1 shl 1
    private const val STATE_HOVER = 1 shl 4
    private const val STATE_FOCUS_WITHIN = 1 shl 6

    private val mainHandler = Handler(Looper.getMainLooper())

    init {
      SoLoader.loadLibrary("nucss_rn_fabric")
    }

    /** Forces class initialization so `libnucss_rn_fabric.so` is loaded before Fabric mounts `<CssView>`. */
    fun ensureLoaded() {
      // Touching companion triggers `init` once.
    }

    /**
     * Always posts asynchronously onto Android's main Looper (even when invoked from the UI thread
     * or across runtime reloads), matching iOS `dispatch_async(dispatch_get_main_queue(), ...)`.
     * Never drops callbacks on reload/teardown so follow-up commit guards (`gFollowUpScheduled`)
     * always reset cleanly.
     */
    @JvmStatic
    @DoNotStrip
    @Suppress("unused")
    fun dispatchMainFromNative(fnPtr: Long) {
      if (fnPtr == 0L) {
        return
      }
      mainHandler.post {
        nativeRunMainCallback(fnPtr)
      }
    }

    /** Zero-copy synchronous delivery of `CssViewState` (`motion` strictly before `paint`) on the UI thread. */
    fun syncCssViewState(
      stateWrapper: StateWrapper,
      view: CssViewGroup,
      surfaceId: Int,
      tag: Int,
      hasCssPaint: Boolean,
      lastPaintRev: Long,
      lastMotionRev: Long,
    ): Boolean {
      return nativeSyncCssViewState(
        stateWrapper,
        view,
        surfaceId,
        tag,
        hasCssPaint,
        lastPaintRev,
        lastMotionRev,
      )
    }

    @JvmStatic
    private external fun nativeRunMainCallback(fnPtr: Long)

    @JvmStatic
    private external fun nativeSyncCssViewState(
      stateWrapper: Any,
      cssView: Any,
      surfaceId: Int,
      tag: Int,
      hasCssPaint: Boolean,
      lastPaintRev: Long,
      lastMotionRev: Long,
    ): Boolean
  }
}
