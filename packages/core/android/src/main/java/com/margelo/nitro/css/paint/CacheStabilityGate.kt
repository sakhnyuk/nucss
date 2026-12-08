// Warm-up gate for process-wide bitmap caches (BoxDrawable, MaskDrawable, DropShadowDrawer).
// Prevents animating keys (size, blur, color, mask) from allocating bitmaps and thrashing LRU caches on every frame.

package com.margelo.nitro.css.paint

/**
 * Allows the initial key on mount (`lastKey == null`) to bake immediately so static screens opening with a
 * transition (e.g. a Fade) do not pay a live draw on frame 1 followed by a mid-transition bake on frame 2.
 * Once a key changes (`key != lastKey`), requires the new key to remain unchanged for at least
 * [minStableDraws] draws or [minStableMs] milliseconds before baking again, preventing animating keys
 * (size, blur, color, mask) from thrashing process-wide LRU caches.
 */
internal class CacheStabilityGate<K : Any>(
  private val minStableDraws: Int = DEFAULT_MIN_DRAWS,
  private val minStableMs: Long = DEFAULT_STABLE_MS,
) {
  companion object {
    const val DEFAULT_MIN_DRAWS = 2
    const val DEFAULT_STABLE_MS = 120L
  }

  private var lastKey: K? = null
  private var firstSeenMs: Long = 0L
  private var stableDraws: Int = 0

  /**
   * Records a draw for [key] at monotonic time [nowMs] (`SystemClock.uptimeMillis()`).
   * Returns `true` on initial mount or once a changed [key] has stayed unchanged for at least
   * [minStableDraws] draws or [minStableMs] ms.
   */
  fun record(key: K, nowMs: Long): Boolean {
    if (lastKey == null) {
      lastKey = key
      firstSeenMs = nowMs
      stableDraws = minStableDraws
      return true
    }
    if (key == lastKey) {
      stableDraws++
      return stableDraws >= minStableDraws || (nowMs - firstSeenMs) >= minStableMs
    }
    lastKey = key
    firstSeenMs = nowMs
    stableDraws = 1
    return false
  }

  /** Clears the tracked key (e.g. when a drawable is cleared or disabled). */
  fun reset() {
    lastKey = null
    firstSeenMs = 0L
    stableDraws = 0
  }
}
