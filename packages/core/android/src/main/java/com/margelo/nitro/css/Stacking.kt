package com.margelo.nitro.css

import android.view.View

// The order of a parent's views: the engine sends each child of a parent whose children are out of tree order
// its rank among them (`-nuc-stack`, 0 the bottom one; crates/nucss-engine/src/stacking.rs). A
// `ViewGroup` draws its children and dispatches touches to them sorted by Z (stable: equal Z keep their index),
// so a Z per child orders both, and NitroUI's own child order is left as it is.
//
// Z is the view's `elevation` (NitroUI's `translate` style uses `translationZ`, which adds to it): the rank
// minus a large constant, so every Z is negative. A view casts a shadow only at a positive Z (our box drawable
// gives every painted view an outline), so none does.

/** One view's place among its siblings; `null` is tree order (its own elevation back). */
internal class Stacking {
  private var platform: Float? = null

  fun set(rank: Int?, view: View) {
    if (rank == null) {
      platform?.let {
        view.elevation = it
        platform = null
      }
      return
    }
    if (platform == null) platform = view.elevation
    val z = (rank - BELOW).toFloat()
    if (view.elevation != z) view.elevation = z
  }

  companion object {
    /** Ranks up to it stay negative; a float holds every integer below 2^24 exactly. */
    const val BELOW = 1 shl 20
  }
}
