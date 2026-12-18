// Platform-neutral host contracts for the Android CSS painter and motion layer.
// Both NitroUI (`@nucss/nitro-ui`) and React Native (`@nucss/rn`) compile the same `native/paint/android/` sources
// and supply their host adapter through `CssPaintHost.adapter` and `CssImageLoader`.

package com.nucss.paint

import android.content.Context
import android.graphics.Path
import android.graphics.drawable.Drawable
import android.view.View

/** A loaded stylesheet image that yields a fresh [Drawable] per tile (vectors stay sharp at any size). */
fun interface CssImageSource {
  fun makeDrawable(): Drawable?
}

/**
 * Platform-neutral asynchronous image loader for stylesheet `url()` entries.
 * Wrappers over external loader handles override [isSameLoader] so re-registering the same loader is a no-op.
 */
interface CssImageLoader {
  fun loadImage(onResult: (image: CssImageSource?, error: String?) -> Unit)
  fun isSameLoader(other: CssImageLoader): Boolean = this === other
}

/** Optional direct-field host for [ViewPaint], avoiding `WeakHashMap` lookups on the hot path. */
interface CssPaintView {
  var viewPaint: ViewPaint?
}

/** Container view capable of inner-padding child clipping and `DropShadowDrawer` pre-draw rendering. */
interface CssContainerView : CssPaintView, CssHitTarget {
  var childClip: Path?
  var dropShadowDrawer: DropShadowDrawer?
}

/** Text view supporting explicit CSS writing direction override (`direction: ltr | rtl`). */
interface CssTextDirectionHost : CssPaintView {
  var cssTextDirection: Int?
}

/**
 * Host adapter contract bridging the platform-independent `com.nucss.paint` / `com.nucss.motion` layers
 * to the embedding runtime (NitroUI in `@nucss/nitro-ui` or React Native Fabric in `@nucss/rn`).
 *
 * UI-thread contract (except [appContext], which may be read safely across threads).
 * Every method has a safe standalone/RN default.
 */
interface CssPaintHostAdapter {
  /** Application context for font cache directory and packaged resources (nullable before host attaches). */
  val appContext: Context? get() = null

  /** Whether the host's own clipping flag (e.g. NitroUI `ViewState.clipsToBounds`) is enabled on [view]. */
  fun clipsToBounds(view: View): Boolean = false

  /** Whether [view] carries NitroUI-style host view state owning a placeholder `GradientDrawable`. */
  fun hasHostViewState(view: View): Boolean = false

  /** Whether the host's own border props paint a visible stroke on [view]. */
  fun hasHostBorder(view: View): Boolean = false

  /** Called after a paint/motion/resize batch to sync host-owned props (`cornerRadius`, `textAlign`, `objectFit`). */
  fun onPaintSynced(view: View, paint: ViewPaint) {}

  /** Called when CSS `visibility: hidden` changes on [view]. */
  fun onCssHiddenChanged(view: View, hidden: Boolean) {}

  /**
   * Called when `-nuc-hit` blocks/unblocks a view not implementing [CssHitTarget].
   * Returning `false` lets [ViewPaint] apply its default `view.isEnabled` fallback.
   * Hosts that coordinate `-nuc-hit` with other interaction blockers (e.g. `inert`, `disabled`, or RN `pointerEvents`)
   * should override this hook and return `true` so interleaved state changes never restore a stale `isEnabled`.
   */
  fun onHitBlockChanged(view: View, blocked: Boolean): Boolean = false

  /** Called when `@font-face` rules or registered font data change. */
  fun onFontsChanged() {}

  /** Called by `MotionClock` when the engine requests a layout-motion tick at `now` (monotonic seconds). */
  fun onMotionTick(now: Double) {}

  /** Called when the host foregrounds an activity/screen after backgrounding. */
  fun onAppShown() {}

  /**
   * Registers host lifecycle callbacks so infinite animations pause in the background.
   * When an observer can be attached, the adapter invokes [beforeAttach] immediately before attaching the
   * observer (or invokes [onStart] directly when the host is already started/resumed and absorbs the
   * initial async resume callback) and returns `true`.
   * When no lifecycle host is available, returns `false` without invoking [beforeAttach] or [onStart].
   */
  fun observeLifecycle(
    beforeAttach: () -> Unit,
    onStart: () -> Unit,
    onStop: () -> Unit,
    onDestroy: () -> Unit,
  ): Boolean = false
}

/** Only hosts that composite children can apply a mode to the whole view. */
internal interface MixBlendModeHost {
  fun setPaintMixBlendMode(view: View, code: Int?): Boolean
}

/** Global host registry for `com.nucss.paint` / `com.nucss.motion` (UI thread). */
object CssPaintHost {
  @Volatile var adapter: CssPaintHostAdapter = DefaultAdapter

  private object DefaultAdapter : CssPaintHostAdapter

  val appContext: Context? get() = adapter.appContext ?: Colors.appContext
  fun clipsToBounds(view: View): Boolean = adapter.clipsToBounds(view)
  fun hasHostViewState(view: View): Boolean = adapter.hasHostViewState(view)
  fun hasHostBorder(view: View): Boolean = adapter.hasHostBorder(view)
  fun onPaintSynced(view: View, paint: ViewPaint) = adapter.onPaintSynced(view, paint)
  fun onCssHiddenChanged(view: View, hidden: Boolean) = adapter.onCssHiddenChanged(view, hidden)
  fun onHitBlockChanged(view: View, blocked: Boolean): Boolean = adapter.onHitBlockChanged(view, blocked)
  fun onFontsChanged() = adapter.onFontsChanged()
  fun onMotionTick(now: Double) = adapter.onMotionTick(now)
  fun onAppShown() = adapter.onAppShown()
  fun observeLifecycle(
    beforeAttach: () -> Unit,
    onStart: () -> Unit,
    onStop: () -> Unit,
    onDestroy: () -> Unit,
  ): Boolean = adapter.observeLifecycle(beforeAttach, onStart, onStop, onDestroy)
}
