package com.nucss.rn

import android.content.Context
import android.content.ContextWrapper
import android.util.Log
import android.view.ActionMode
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.ViewGroup
import android.view.ViewTreeObserver
import android.view.Window
import com.facebook.react.bridge.LifecycleEventListener
import com.facebook.react.bridge.ReactApplicationContext
import com.facebook.react.bridge.UiThreadUtil
import com.facebook.react.uimanager.ReactRoot
import com.facebook.react.uimanager.ThemedReactContext
import com.facebook.react.uimanager.TouchTargetHelper
import com.facebook.react.uimanager.UIManagerHelper
import java.lang.ref.WeakReference
import java.util.WeakHashMap

/**
 * Native Android `:active`, `:hover`, and `:focus`/`:focus-within` observer.
 *
 * - Static nested `NucWindowCallback` holding `WeakReference`s (zero Activity/Window leaks).
 * - Multi-touch tracking per `pointerId` with independent per-pointer `touchSlop`.
 * - Multi-window support for `<Modal>` / `Dialog` via `ExtraWindowEventListener`.
 * - Automatic `Window.Callback` reconnection when `ActionMode` replaces the window callback.
 */
class NucStateObserver(
  private val reactContext: ReactApplicationContext,
  private val nativeRuntime: NucRnNativeRuntime,
) : LifecycleEventListener {

  private class PointerEntry(
    val surfaceId: Int,
    val tags: IntArray,
    val downX: Float,
    val downY: Float,
    var cancelled: Boolean = false,
  )

  private class WindowAttachment(
    val decorRef: WeakReference<View>,
    var originalCallbackRef: WeakReference<Window.Callback>,
    var installedCallbackRef: WeakReference<NucWindowCallback>,
    val focusListener: ViewTreeObserver.OnGlobalFocusChangeListener,
    val touchSlopSq: Float,
    val pointers: HashMap<Int, PointerEntry> = HashMap(),
    val activeSurfaces: HashSet<Int> = HashSet(),
    var hoveredSurfaceId: Int = -1,
    var hoveredTags: IntArray = EMPTY_INT_ARRAY,
  )

  private var started = false
  private val attachments = WeakHashMap<Window, WindowAttachment>()
  private val tmpCoords = FloatArray(2)
  private val extraWindowHelper = NucExtraWindowHelper(
    reactContext = reactContext,
    onCreateWindow = { window ->
      UiThreadUtil.runOnUiThread {
        if (started) {
          attachToWindow(window)
        }
      }
    },
    onDestroyWindow = { window ->
      UiThreadUtil.runOnUiThread {
        detachFromWindow(window)
      }
    },
  )

  fun start() {
    UiThreadUtil.runOnUiThread {
      if (started) {
        attachToCurrentActivity()
        return@runOnUiThread
      }
      started = true
      reactContext.addLifecycleEventListener(this)
      extraWindowHelper.start()
      attachToCurrentActivity()
    }
  }

  fun stop() {
    UiThreadUtil.runOnUiThread {
      if (!started) {
        return@runOnUiThread
      }
      started = false
      reactContext.removeLifecycleEventListener(this)
      extraWindowHelper.stop()
      detachAllWindows()
    }
  }

  override fun onHostResume() {
    UiThreadUtil.runOnUiThread {
      if (started) {
        attachToCurrentActivity()
      }
    }
  }

  override fun onHostPause() {
    UiThreadUtil.runOnUiThread {
      clearAllActivePointers()
    }
  }

  override fun onHostDestroy() {
    UiThreadUtil.runOnUiThread {
      clearAllActivePointers()
      detachAllWindows()
    }
  }

  private fun attachToCurrentActivity() {
    val activity = reactContext.currentActivity ?: return
    val window = activity.window ?: return
    attachToWindow(window)
  }

  private fun attachToWindow(window: Window) {
    val existingAttachment = attachments[window]
    if (existingAttachment != null) {
      ensureCallbackAttached(window)
      return
    }

    val decor = window.decorView ?: return
    val currentCb = window.callback ?: return
    if (currentCb is NucWindowCallback) {
      return
    }
    val slop = ViewConfiguration.get(decor.context).scaledTouchSlop.toFloat()
    val slopSq = slop * slop

    val wrapper = NucWindowCallback(currentCb, this, window)
    window.callback = wrapper

    val focusListener = ViewTreeObserver.OnGlobalFocusChangeListener { oldFocus, newFocus ->
      handleFocusChanged(oldFocus, newFocus)
    }
    decor.viewTreeObserver.addOnGlobalFocusChangeListener(focusListener)

    attachments[window] = WindowAttachment(
      decorRef = WeakReference(decor),
      originalCallbackRef = WeakReference(currentCb),
      installedCallbackRef = WeakReference(wrapper),
      focusListener = focusListener,
      touchSlopSq = slopSq,
    )
    Log.i(TAG, "[nucss-rn] android: NucStateObserver attached to window (touchSlop=$slop)")
  }

  private fun detachFromWindow(window: Window) {
    val att = attachments.remove(window) ?: return
    clearWindowPointers(att)
    val installed = att.installedCallbackRef.get()
    val original = att.originalCallbackRef.get()
    if (installed != null && original != null && window.callback === installed) {
      window.callback = original
    }
    val decor = att.decorRef.get()
    if (decor != null && decor.viewTreeObserver.isAlive) {
      decor.viewTreeObserver.removeOnGlobalFocusChangeListener(att.focusListener)
    }
  }

  private fun detachAllWindows() {
    val windows = ArrayList(attachments.keys)
    for (w in windows) {
      detachFromWindow(w)
    }
  }

  private fun clearAllActivePointers() {
    for (att in attachments.values) {
      clearWindowPointers(att)
    }
  }

  private fun clearWindowPointers(att: WindowAttachment) {
    if (att.hoveredSurfaceId > 0) {
      val prevHoverSid = att.hoveredSurfaceId
      att.hoveredSurfaceId = -1
      att.hoveredTags = EMPTY_INT_ARRAY
      nativeRuntime.clearHoverSurface(prevHoverSid)
    }
    if (att.pointers.isEmpty() && att.activeSurfaces.isEmpty()) {
      return
    }
    att.pointers.clear()
    if (att.activeSurfaces.isEmpty()) {
      return
    }
    if (att.activeSurfaces.size == 1) {
      val sid = att.activeSurfaces.first()
      att.activeSurfaces.clear()
      nativeRuntime.clearActiveSurface(sid)
      return
    }
    val affected = att.activeSurfaces.toIntArray()
    att.activeSurfaces.clear()
    for (sid in affected) {
      nativeRuntime.clearActiveSurface(sid)
    }
  }

  internal fun ensureCallbackAttached(window: Window?) {
    if (window == null || !started) return
    val att = attachments[window] ?: return
    val currentCb = window.callback ?: return
    if (currentCb is NucWindowCallback) {
      return
    }
    val rewrapped = NucWindowCallback(currentCb, this, window)
    att.originalCallbackRef = WeakReference(currentCb)
    att.installedCallbackRef = WeakReference(rewrapped)
    window.callback = rewrapped
    Log.i(TAG, "[nucss-rn] android: NucStateObserver reconnected Window.Callback after ActionMode")
  }

  private fun safeSurfaceId(view: View?): Int {
    if (view == null) {
      return -1
    }
    if (view is ReactRoot) {
      return view.getRootViewTag()
    }
    var ctx = view.context
    while (ctx !is ThemedReactContext && ctx is ContextWrapper) {
      ctx = ctx.baseContext
    }
    if (ctx is ThemedReactContext) {
      return UIManagerHelper.getSurfaceId(ctx)
    }
    return -1
  }

  private fun hitTestPointer(decor: ViewGroup, x: Float, y: Float): Pair<Int, IntArray>? {
    val targets = findTargets(decor, x, y)
    val hit = resolveReactHit(targets)
    if (hit != null) {
      return hit
    }
    // A full-window overlay (e.g. the Expo dev menu) may pass touches through.
    // Its deepest view can also be a plain label inside a native button.
    // Inspect the whole native path before looking for a React root below it.
    var hasNativeView = false
    for (target in targets) {
      val view = target.getView() ?: continue
      if (view.isClickable || view.isLongClickable || view.isContextClickable) return null
      hasNativeView = true
    }
    return if (hasNativeView) hitTestReactRoots(decor, x, y) else null
  }

  /** Tests the topmost React root first. [x] and [y] are relative to [parent]. */
  private fun hitTestReactRoots(parent: ViewGroup, x: Float, y: Float): Pair<Int, IntArray>? {
    for (i in parent.childCount - 1 downTo 0) {
      val child = parent.getChildAt(i) as? ViewGroup ?: continue
      if (child.visibility != View.VISIBLE) continue
      val childX = x + parent.scrollX - child.x
      val childY = y + parent.scrollY - child.y
      if (childX < 0 || childX >= child.width || childY < 0 || childY >= child.height) continue
      val hit = if (child is ReactRoot) {
        resolveReactHit(findTargets(child, childX, childY))
      } else {
        hitTestReactRoots(child, childX, childY)
      }
      if (hit != null) {
        return hit
      }
    }
    return null
  }

  private fun findTargets(root: ViewGroup, x: Float, y: Float): List<TouchTargetHelper.ViewTarget> =
    try {
      TouchTargetHelper.findTargetPathAndCoordinatesForTouch(x, y, root, tmpCoords)
    } catch (_: Throwable) {
      emptyList()
    }

  private fun resolveReactHit(targets: List<TouchTargetHelper.ViewTarget>): Pair<Int, IntArray>? {
    if (targets.isEmpty()) {
      return null
    }

    var surfaceId = -1
    var cachedCtx: Context? = null
    var cachedSid = -1
    val tagSet = LinkedHashSet<Int>(targets.size + 8)
    var deepestReactView: View? = null

    fun surfaceIdFast(v: View): Int {
      if (v is ReactRoot) {
        return v.getRootViewTag()
      }
      val ctx = v.context
      if (ctx === cachedCtx) {
        return cachedSid
      }
      val sid = safeSurfaceId(v)
      cachedCtx = ctx
      cachedSid = sid
      return sid
    }

    for (i in 0 until targets.size) {
      val target = targets[i]
      val v = target.getView()
      val id = target.getViewId()
      if (v != null) {
        val sid = surfaceIdFast(v)
        if (sid > 0) {
          if (surfaceId <= 0) {
            surfaceId = sid
          }
          if (deepestReactView == null) {
            deepestReactView = v
          }
          if (id > 0) {
            tagSet.add(id)
          }
        }
      } else if (id > 0) {
        tagSet.add(id)
      }
    }

    var cur: View? = deepestReactView
    while (cur != null) {
      val sid = surfaceIdFast(cur)
      if (sid > 0) {
        if (surfaceId <= 0) {
          surfaceId = sid
        }
        if (cur.id > 0) {
          tagSet.add(cur.id)
        }
        if (cur is ReactRoot) {
          break
        }
      }
      cur = cur.parent as? View
    }

    if (surfaceId <= 0 || tagSet.isEmpty()) {
      return null
    }
    return surfaceId to tagSet.toIntArray()
  }

  private fun syncSurfaceActiveUnion(att: WindowAttachment, surfaceId: Int) {
    if (surfaceId <= 0) return
    var activeCount = 0
    var singleEntry: PointerEntry? = null
    for (entry in att.pointers.values) {
      if (!entry.cancelled && entry.surfaceId == surfaceId) {
        activeCount++
        singleEntry = entry
      }
    }
    when (activeCount) {
      0 -> {
        if (att.activeSurfaces.remove(surfaceId)) {
          nativeRuntime.clearActiveSurface(surfaceId)
        }
      }
      1 -> {
        att.activeSurfaces.add(surfaceId)
        nativeRuntime.setActiveTags(surfaceId, singleEntry!!.tags)
      }
      else -> {
        val union = LinkedHashSet<Int>()
        for (entry in att.pointers.values) {
          if (!entry.cancelled && entry.surfaceId == surfaceId) {
            for (tag in entry.tags) union.add(tag)
          }
        }
        att.activeSurfaces.add(surfaceId)
        nativeRuntime.setActiveTags(surfaceId, union.toIntArray())
      }
    }
  }

  internal fun handleTouchEvent(window: Window?, event: MotionEvent) {
    if (window == null) return
    val att = attachments[window] ?: return
    if (!nativeRuntime.isActiveStateWatched()) {
      if (att.pointers.isNotEmpty()) {
        clearWindowPointers(att)
      }
      return
    }
    val decor = att.decorRef.get() as? ViewGroup ?: return

    when (event.actionMasked) {
      MotionEvent.ACTION_DOWN -> {
        clearWindowPointers(att)
        val pid = event.getPointerId(0)
        val x = event.getX(0)
        val y = event.getY(0)
        val hit = hitTestPointer(decor, x, y) ?: return
        att.pointers[pid] = PointerEntry(hit.first, hit.second, x, y, cancelled = false)
        syncSurfaceActiveUnion(att, hit.first)
      }

      MotionEvent.ACTION_POINTER_DOWN -> {
        val idx = event.actionIndex
        if (idx < 0 || idx >= event.pointerCount) return
        val pid = event.getPointerId(idx)
        val x = event.getX(idx)
        val y = event.getY(idx)
        val hit = hitTestPointer(decor, x, y) ?: return
        att.pointers[pid] = PointerEntry(hit.first, hit.second, x, y, cancelled = false)
        syncSurfaceActiveUnion(att, hit.first)
      }

      MotionEvent.ACTION_MOVE -> {
        if (att.pointers.isEmpty()) return
        var affectedSurfaces: HashSet<Int>? = null
        for ((pid, entry) in att.pointers) {
          if (entry.cancelled) continue
          val idx = event.findPointerIndex(pid)
          if (idx < 0) continue
          val dx = event.getX(idx) - entry.downX
          val dy = event.getY(idx) - entry.downY
          if (dx * dx + dy * dy > att.touchSlopSq) {
            entry.cancelled = true
            if (affectedSurfaces == null) affectedSurfaces = HashSet()
            affectedSurfaces.add(entry.surfaceId)
          }
        }
        if (affectedSurfaces != null) {
          for (sid in affectedSurfaces) {
            syncSurfaceActiveUnion(att, sid)
          }
        }
      }

      MotionEvent.ACTION_POINTER_UP -> {
        val idx = event.actionIndex
        if (idx < 0 || idx >= event.pointerCount) return
        val pid = event.getPointerId(idx)
        val removed = att.pointers.remove(pid) ?: return
        syncSurfaceActiveUnion(att, removed.surfaceId)
      }

      MotionEvent.ACTION_UP,
      MotionEvent.ACTION_CANCEL -> {
        clearWindowPointers(att)
      }
    }
  }

  internal fun handleGenericMotionEvent(window: Window?, event: MotionEvent) {
    if (window == null) return
    val att = attachments[window] ?: return
    if (!nativeRuntime.isHoverStateWatched()) {
      if (att.hoveredSurfaceId > 0) {
        val prevSid = att.hoveredSurfaceId
        att.hoveredSurfaceId = -1
        att.hoveredTags = EMPTY_INT_ARRAY
        nativeRuntime.clearHoverSurface(prevSid)
      }
      return
    }

    when (event.actionMasked) {
      MotionEvent.ACTION_HOVER_ENTER,
      MotionEvent.ACTION_HOVER_MOVE -> {
        val decor = att.decorRef.get() as? ViewGroup ?: return
        val hit = hitTestPointer(decor, event.x, event.y)
        if (hit == null) {
          if (att.hoveredSurfaceId > 0) {
            val prevSid = att.hoveredSurfaceId
            att.hoveredSurfaceId = -1
            att.hoveredTags = EMPTY_INT_ARRAY
            nativeRuntime.clearHoverSurface(prevSid)
          }
          return
        }
        val (surfaceId, tags) = hit
        if (surfaceId == att.hoveredSurfaceId && tags.contentEquals(att.hoveredTags)) {
          return
        }
        if (att.hoveredSurfaceId > 0 && att.hoveredSurfaceId != surfaceId) {
          nativeRuntime.clearHoverSurface(att.hoveredSurfaceId)
        }
        att.hoveredSurfaceId = surfaceId
        att.hoveredTags = tags
        nativeRuntime.setHoverTags(surfaceId, tags)
      }

      MotionEvent.ACTION_HOVER_EXIT -> {
        if (att.hoveredSurfaceId > 0) {
          val prevSid = att.hoveredSurfaceId
          att.hoveredSurfaceId = -1
          att.hoveredTags = EMPTY_INT_ARRAY
          nativeRuntime.clearHoverSurface(prevSid)
        }
      }
    }
  }

  private fun handleFocusChanged(oldFocus: View?, newFocus: View?) {
    if (!nativeRuntime.isFocusStateWatched()) {
      return
    }
    val oldSurfaceId = safeSurfaceId(oldFocus)
    val newSurfaceId = safeSurfaceId(newFocus)
    val oldTag = if (oldSurfaceId > 0 && oldFocus != null && oldFocus.id > 0) oldFocus.id else 0
    val newTag = if (newSurfaceId > 0 && newFocus != null && newFocus.id > 0) newFocus.id else 0

    if (oldTag == 0 && newTag == 0) {
      return
    }

    if (oldSurfaceId > 0 && newSurfaceId > 0 && oldSurfaceId == newSurfaceId) {
      nativeRuntime.setFocusedNode(newSurfaceId, oldTag, newTag)
    } else {
      if (oldSurfaceId > 0 && oldTag > 0) {
        nativeRuntime.setFocusedNode(oldSurfaceId, oldTag, 0)
      }
      if (newSurfaceId > 0 && newTag > 0) {
        nativeRuntime.setFocusedNode(newSurfaceId, 0, newTag)
      }
    }
  }

  // Static nested class (no `inner`): holds only WeakReferences to observer and window.
  private class NucWindowCallback(
    private val delegate: Window.Callback,
    observer: NucStateObserver,
    window: Window,
  ) : Window.Callback by delegate {
    private val observerRef = WeakReference(observer)
    private val windowRef = WeakReference(window)

    override fun dispatchTouchEvent(event: MotionEvent?): Boolean {
      if (event != null) {
        observerRef.get()?.handleTouchEvent(windowRef.get(), event)
      }
      return delegate.dispatchTouchEvent(event)
    }

    override fun dispatchGenericMotionEvent(event: MotionEvent?): Boolean {
      if (event != null) {
        observerRef.get()?.handleGenericMotionEvent(windowRef.get(), event)
      }
      return delegate.dispatchGenericMotionEvent(event)
    }

    override fun onWindowStartingActionMode(callback: ActionMode.Callback?): ActionMode? {
      val mode = delegate.onWindowStartingActionMode(callback)
      observerRef.get()?.ensureCallbackAttached(windowRef.get())
      return mode
    }

    override fun onWindowStartingActionMode(
      callback: ActionMode.Callback?,
      type: Int,
    ): ActionMode? {
      val mode = delegate.onWindowStartingActionMode(callback, type)
      observerRef.get()?.ensureCallbackAttached(windowRef.get())
      return mode
    }

    override fun onActionModeStarted(mode: ActionMode?) {
      delegate.onActionModeStarted(mode)
      observerRef.get()?.ensureCallbackAttached(windowRef.get())
    }

    override fun onActionModeFinished(mode: ActionMode?) {
      delegate.onActionModeFinished(mode)
      observerRef.get()?.ensureCallbackAttached(windowRef.get())
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
      delegate.onWindowFocusChanged(hasFocus)
      if (hasFocus) {
        observerRef.get()?.ensureCallbackAttached(windowRef.get())
      }
    }
  }

  companion object {
    private const val TAG = "NucssRn"
    private val EMPTY_INT_ARRAY = IntArray(0)
  }
}
