package com.nucss.rnlite

import android.content.ContextWrapper
import android.view.View
import com.facebook.jni.HybridData
import com.facebook.proguard.annotations.DoNotStrip
import com.facebook.react.R
import com.facebook.react.bridge.ReactApplicationContext
import com.facebook.react.bridge.ReadableMap
import com.facebook.react.bridge.ReadableNativeMap
import com.facebook.react.bridge.UiThreadUtil
import com.facebook.react.fabric.FabricUIManager
/* === rn-js-api === */
import com.facebook.react.common.annotations.FrameworkAPI
import com.facebook.react.turbomodule.core.CallInvokerHolderImpl
/* === /rn-js-api === */
import com.facebook.react.turbomodule.core.interfaces.BindingsInstallerHolder
import com.facebook.react.uimanager.ThemedReactContext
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

  // Lock-free mirror of NucRnRegistry::sheetWatchedStates() updated when registerStyles runs (m1).
  private val watchedStatesMask = AtomicInteger(0)

  /* === rn-js-api === */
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
  /* === /rn-js-api === */

  fun isActiveStateWatched(): Boolean = (watchedStatesMask.get() and STATE_ACTIVE) != 0

  fun isFocusStateWatched(): Boolean =
    (watchedStatesMask.get() and (STATE_FOCUS or STATE_FOCUS_WITHIN)) != 0

  /* === rn-targets-states === */
  fun isHoverStateWatched(): Boolean = (watchedStatesMask.get() and STATE_HOVER) != 0
  /* === /rn-targets-states === */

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
    /* === rn-js-api === */
    attachCallInvokerAndEnvironment()
    /* === /rn-js-api === */
    val fabric = resolveFabricUIManager()
    return getBindingsInstallerCxx(fabric)
  }

  @Suppress("DEPRECATION")
  fun ensureInstalled(): Boolean {
    /* === rn-js-api === */
    attachCallInvokerAndEnvironment()
    /* === /rn-js-api === */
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

  /* === rn-targets-states === */
  fun setHoverTags(surfaceId: Int, tags: IntArray) {
    nativeSetHoverTags(surfaceId, tags)
  }

  fun clearHoverSurface(surfaceId: Int) {
    nativeClearHoverSurface(surfaceId)
  }
  /* === /rn-targets-states === */

  fun uninstall() {
    motionDriver.dispose()
    /* === rn-js-api === */
    environmentObserver.stop()
    /* === /rn-js-api === */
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

  /**
   * Invoked synchronously on the Android UI thread from nativeDrainPreallocPatches() inside
   * UIManagerListener.didMountItems() (strictly before Choreographer.CALLBACK_TRAVERSAL).
   *
   * Applies one shared read-only ReadableNativeMap across a batch of tags directly via
   * MountingManager.updatePropsSynchronously() when available so we do NOT trigger
   * SurfaceMountingManager.storeSynchronousMountPropsOverride(), which in RN 0.88+
   * (overrideBySynchronousMountPropsAtMountingAndroid=true) would permanently pin mount-time
   * `opacity` and `transform` values against all subsequent Fabric commits.
   *
   * Returns `null` when every tag in `tags` was applied (or concurrently unmounted), or an
   * `IntArray` of local indices into `tags` for views not yet mounted so nativeDrainPreallocPatches()
   * can retry after Insert.
   */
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
    val direct = resolveDirectUpdateProps(fabric)
    var unresolved: IntArray? = null
    var unresolvedCount = 0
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
      if (!preallocOwners.bind(view, direct?.first ?: fabric, surfaceId, tag, generation, birth)) continue
      try {
        applyPreallocatedProps(view) {
          if (direct != null) {
            direct.second.invoke(direct.first, tag, props)
          } else {
            fabric.synchronouslyUpdateViewOnUIThread(tag, props)
          }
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

  /**
   * Applies a visual-only motion frame directly via MountingManager.updatePropsSynchronously()
   * (zero Yoga, zero storeSynchronousMountPropsOverride).
   * Returns false when the direct path is unavailable or the view is not mounted so C++
   * safely falls back to ShadowTree::commit (never calls synchronouslyUpdateViewOnUIThread).
   */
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
  private external fun nativeClaimPrealloc(surfaceId: Int, tag: Int, generation: Long, ticket: Long): Long
  private external fun nativeSetActiveTags(surfaceId: Int, tags: IntArray)
  private external fun nativeClearActiveSurface(surfaceId: Int)
  private external fun nativeSetFocusedNode(surfaceId: Int, oldTag: Int, newTag: Int)
  /* === rn-targets-states === */
  private external fun nativeSetHoverTags(surfaceId: Int, tags: IntArray)
  private external fun nativeClearHoverSurface(surfaceId: Int)
  /* === /rn-targets-states === */
  private external fun nativeUninstall()
  /* === rn-js-api === */
  @OptIn(FrameworkAPI::class)
  private external fun nativeSetCallInvoker(callInvokerHolder: CallInvokerHolderImpl?)
  private external fun nativeSetColorRoles(dark: Boolean, roles: IntArray)
  private external fun nativeSetSafeAreaInsets(top: Float, right: Float, bottom: Float, left: Float)
  /* === /rn-js-api === */
  private external fun nativeOnMotionFrame()

  companion object {
    // Mirrors NucRnStateBits in crates/nucss-rn/include/nucss_rn.h.
    private const val STATE_ACTIVE = 1 shl 0
    private const val STATE_FOCUS = 1 shl 1
    /* === rn-targets-states === */
    private const val STATE_HOVER = 1 shl 4
    /* === /rn-targets-states === */
    private const val STATE_FOCUS_WITHIN = 1 shl 6

    init {
      SoLoader.loadLibrary("nucss_rn_lite_fabric")
    }
  }
}
