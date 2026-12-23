package com.nucss.rn

import android.os.Handler
import android.os.Looper
import android.content.ContextWrapper
import android.view.View
import com.facebook.jni.HybridData
import com.facebook.proguard.annotations.DoNotStrip
import com.facebook.react.R
import com.facebook.react.bridge.ReactApplicationContext
import com.facebook.react.bridge.ReadableMap
import com.facebook.react.bridge.ReadableNativeMap
import com.facebook.react.bridge.UiThreadUtil
import com.facebook.react.common.annotations.FrameworkAPI
import com.facebook.react.fabric.FabricUIManager
import com.facebook.react.fabric.mounting.SurfaceMountingManager
import com.facebook.react.turbomodule.core.CallInvokerHolderImpl
import com.facebook.react.turbomodule.core.interfaces.BindingsInstallerHolder
import com.facebook.react.uimanager.StateWrapper
import com.facebook.react.uimanager.ThemedReactContext
import com.facebook.react.uimanager.UIManagerHelper
import com.facebook.react.uimanager.common.UIManagerType
import com.facebook.soloader.SoLoader
import java.lang.ref.WeakReference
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
  private var cachedGetSurfaceManagerMethod: Method? = null

  @Volatile
  private var cachedGetSurfaceManagerForViewMethod: Method? = null

  @Volatile
  private var mountingManagerLookupDone: Boolean = false

  // Prefer SurfaceMountingManager.updatePropsSynchronously to avoid a
  // persistent synchronous props override. Cache the reflective lookup and
  // fall back to FabricUIManager when direct access is unavailable.
  @Volatile
  private var cachedSmmUpdatePropsMethod: Method? = null

  // UI-thread-only single-entry SurfaceMountingManager cache (avoids even a once-per-batch
  // reflection call on steady-state single-surface mounts and 120fps motion frames).
  private var lastSurfaceId: Int = -1
  private var lastSurfaceManagerRef: WeakReference<SurfaceMountingManager>? = null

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

  private val preallocOwners = PreallocOwners()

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
    cachedGetSurfaceManagerMethod = null
    cachedGetSurfaceManagerForViewMethod = null
    mountingManagerLookupDone = false
    cachedSmmUpdatePropsMethod = null
    lastSurfaceId = -1
    lastSurfaceManagerRef = null
  }

  private fun ensureMountingManagerAccess(fabric: FabricUIManager): Boolean {
    if (mountingManagerLookupDone) {
      return cachedMountingManager != null
    }
    var mm: Any? = null
    var getSmm: Method? = null
    var getSmmForView: Method? = null
    try {
      val field =
        FabricUIManager::class.java.declaredFields.firstOrNull { f ->
          f.name == "mMountingManager" || f.type.name.endsWith(".MountingManager")
        }
      if (field != null) {
        field.isAccessible = true
        mm = field.get(fabric)
        if (mm != null) {
          getSmm =
            mm.javaClass.getMethod("getSurfaceManager", Int::class.javaPrimitiveType).apply {
              isAccessible = true
            }
          getSmmForView =
            mm.javaClass.getMethod("getSurfaceManagerForView", Int::class.javaPrimitiveType).apply {
              isAccessible = true
            }
        }
      }
    } catch (_: Throwable) {
      mm = null
      getSmm = null
      getSmmForView = null
    }
    cachedMountingManager = mm
    cachedGetSurfaceManagerMethod = getSmm
    cachedGetSurfaceManagerForViewMethod = getSmmForView
    cachedSmmUpdatePropsMethod =
      if (mm != null) {
        findPublicMethod(
          SurfaceMountingManager::class.java,
          "updatePropsSynchronously",
          Int::class.javaPrimitiveType!!,
          ReadableMap::class.java,
        )
      } else {
        null
      }
    mountingManagerLookupDone = true
    return mm != null
  }

  private fun updateViewPropsSynchronously(
    fabric: FabricUIManager,
    smm: SurfaceMountingManager,
    tag: Int,
    props: ReadableNativeMap,
  ) {
    val updateMethod = cachedSmmUpdatePropsMethod
    if (updateMethod != null) {
      updateMethod.invoke(smm, tag, props)
    } else {
      fabric.synchronouslyUpdateViewOnUIThread(tag, props)
    }
  }

  private fun resolveSurfaceManager(surfaceId: Int): SurfaceMountingManager? {
    if (surfaceId <= 0) {
      return null
    }
    if (surfaceId == lastSurfaceId) {
      val cached = lastSurfaceManagerRef?.get()
      if (cached != null && !cached.isStopped) {
        return cached
      }
    }
    val mm = cachedMountingManager ?: return null
    val method = cachedGetSurfaceManagerMethod ?: return null
    val smm = try {
      method.invoke(mm, surfaceId) as? SurfaceMountingManager
    } catch (_: Throwable) {
      null
    }
    if (smm != null && !smm.isStopped) {
      lastSurfaceId = surfaceId
      lastSurfaceManagerRef = WeakReference(smm)
    }
    return smm
  }

  private fun resolveSurfaceManagerForView(tag: Int): SurfaceMountingManager? {
    val cached = lastSurfaceManagerRef?.get()
    if (cached != null && !cached.isStopped && cached.getViewExists(tag)) {
      return cached
    }
    val mm = cachedMountingManager ?: return null
    val method = cachedGetSurfaceManagerForViewMethod ?: return null
    val smm = try {
      method.invoke(mm, tag) as? SurfaceMountingManager
    } catch (_: Throwable) {
      null
    }
    if (smm != null && !smm.isStopped) {
      lastSurfaceId = smm.surfaceId
      lastSurfaceManagerRef = WeakReference(smm)
    }
    return smm
  }

  @DoNotStrip
  @Suppress("unused")
  fun applyPreallocBatchFromNative(
    surfaceId: Int,
    tags: IntArray,
    generation: Long,
    ticket: Long,
    props: ReadableNativeMap,
  ): IntArray? {
    if (tags.isEmpty() || surfaceId <= 0) {
      return null
    }
    val fabric = resolveFabricUIManager() ?: return IntArray(tags.size) { it }
    val hasDirectAccess = ensureMountingManagerAccess(fabric)
    var unresolved: IntArray? = null
    var unresolvedCount = 0

    if (hasDirectAccess) {
      val surfaceSmm = resolveSurfaceManager(surfaceId)
      if (surfaceSmm != null && surfaceSmm.isStopped) {
        return null
      }
      for (i in tags.indices) {
        val tag = tags[i]
        if (tag <= 0) continue
        val smm = surfaceSmm ?: resolveSurfaceManagerForView(tag)
        if (smm == null) {
          if (unresolved == null) {
            unresolved = IntArray(tags.size - i)
          }
          unresolved[unresolvedCount++] = i
          continue
        }
        if (smm.isStopped || smm.surfaceId != surfaceId) {
          continue
        }
        if (!smm.getViewExists(tag)) {
          if (unresolved == null) {
            unresolved = IntArray(tags.size - i)
          }
          unresolved[unresolvedCount++] = i
          continue
        }
        val view = try {
          smm.getView(tag)
        } catch (_: Throwable) {
          null
        }
        if (view != null && view.id != tag) continue
        if (view == null || !inserted(view)) {
          if (unresolved == null) {
            unresolved = IntArray(tags.size - i)
          }
          unresolved[unresolvedCount++] = i
          continue
        }
        val birth = nativeClaimPrealloc(surfaceId, tag, generation, ticket)
        if (!preallocOwners.bind(view, smm, surfaceId, tag, generation, birth)) continue
        if (view is CssViewGroup && view.consumeCreatedWithCommittedProps()) {
          continue
        }
        try {
          applyPreallocatedProps(view) { updateViewPropsSynchronously(fabric, smm, tag, props) }
        } catch (_: Throwable) {
          // View may have been unmounted concurrently.
        }
      }
    } else {
      for (i in tags.indices) {
        val tag = tags[i]
        if (tag <= 0) continue
        val view = try {
          fabric.resolveView(tag)
        } catch (_: Throwable) {
          null
        }
        if (view != null && (view.id != tag || preallocSurfaceId(view) != surfaceId)) continue
        if (view == null || !inserted(view)) {
          if (unresolved == null) {
            unresolved = IntArray(tags.size - i)
          }
          unresolved[unresolvedCount++] = i
          continue
        }
        val birth = nativeClaimPrealloc(surfaceId, tag, generation, ticket)
        if (!preallocOwners.bind(view, fabric, surfaceId, tag, generation, birth)) continue
        if (view is CssViewGroup && view.consumeCreatedWithCommittedProps()) {
          continue
        }
        try {
          applyPreallocatedProps(view) { fabric.synchronouslyUpdateViewOnUIThread(tag, props) }
        } catch (_: Throwable) {
          // View may have been unmounted concurrently.
        }
      }
    }

    if (unresolved == null) {
      return null
    }
    return if (unresolvedCount == unresolved.size) unresolved else unresolved.copyOf(unresolvedCount)
  }

  // Setting a background after Fabric's padding mount can put the EditText
  // theme insets back. Fabric already mounted the layout. Keep the
  // padding Fabric measured, including density rounding and RTL resolution.
  private inline fun applyPreallocatedProps(view: View, update: () -> Unit) {
    if (view !is com.facebook.react.views.textinput.ReactEditText) {
      update()
      return
    }
    val left = view.paddingLeft
    val top = view.paddingTop
    val right = view.paddingRight
    val bottom = view.paddingBottom
    try {
      update()
    } finally {
      if (view.paddingLeft != left || view.paddingTop != top ||
          view.paddingRight != right || view.paddingBottom != bottom) {
        view.setPadding(left, top, right, bottom)
      }
    }
  }

  // View-based UIManagerHelper unwraps just one ContextWrapper and reports a soft
  // exception on failure. Inspect the context chain only when no surface manager is known.
  private fun preallocSurfaceId(view: View): Int {
    var context = view.context
    if (context is ThemedReactContext) return context.surfaceId
    val seen = java.util.IdentityHashMap<ContextWrapper, Boolean>()
    while (context is ContextWrapper) {
      if (seen.put(context, true) != null) break
      context = context.baseContext
      if (context is ThemedReactContext) return context.surfaceId
    }
    return View.NO_ID
  }

  // removeClippedSubviews can keep an inserted child in the logical child array
  // without attaching it until a scroll, which does not dispatch another Fabric mount.
  private fun inserted(view: View): Boolean =
    view.parent != null || view.getTag(R.id.view_clipped) == true

  @DoNotStrip
  @Suppress("unused")
  fun scheduleMotionFromNative(mode: Int, delayMs: Double, seq: Long) {
    motionDriver.schedule(mode, delayMs, seq)
  }

  @DoNotStrip
  @Suppress("unused")
  fun applyMotionVisualPatchFromNative(tag: Int, props: ReadableNativeMap): Boolean {
    val fabric = resolveFabricUIManager() ?: return false
    if (ensureMountingManagerAccess(fabric)) {
      val smm = resolveSurfaceManagerForView(tag) ?: return false
      if (smm.isStopped || !smm.getViewExists(tag)) {
        return false
      }
      return try {
        updateViewPropsSynchronously(fabric, smm, tag, props)
        true
      } catch (_: Throwable) {
        false
      }
    }
    return try {
      fabric.resolveView(tag) ?: return false
      fabric.synchronouslyUpdateViewOnUIThread(tag, props)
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
  private external fun nativeClaimPrealloc(surfaceId: Int, tag: Int, generation: Long, ticket: Long): Long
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
