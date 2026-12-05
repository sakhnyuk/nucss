package com.margelo.nitro.css

import android.graphics.drawable.Drawable
import android.view.View
import android.view.ViewGroup
import java.util.Collections
import java.util.IdentityHashMap

// `visibility: hidden` (and `collapse`, which the engine sends as `hidden`): the view keeps its place in the layout and
// draws nothing of its own, while a child whose own `visibility` is `visible` still shows (CSS Display 3 §4; the
// property inherits, so a child hides too unless it says otherwise). The Kotlin form of ios/Paint/Visibility.swift.
//
// `View.INVISIBLE` and a zero alpha hide the whole subtree, and NitroUI sets the view's visibility itself (React's
// Suspense), so neither fits a container. A container's own drawing is its background and foreground drawables: ours
// (`BoxDrawable`, `OutlineDrawable`) draw nothing while concealed, another one (NitroUI's own background) is modulated to
// alpha 0 and back to 255. A leaf — a text, an image, a text field, no `ViewGroup` — is made transparent by the paint's
// alpha (`ViewPaint.applyAlpha`).

/** What `visibility: hidden` took from one container's drawing. */
internal class Concealment {
  /** The drawables of others set to alpha 0 here, set back to 255 (a drawable's alpha is a modulation; 255 is none). */
  private val faded: MutableSet<Drawable> = Collections.newSetFromMap(IdentityHashMap())

  fun conceal(view: View) {
    hide(view.background)
    hide(view.foreground)
  }

  fun reveal(view: View) {
    for (d in listOf(view.background, view.foreground)) {
      when (d) {
        is BoxDrawable -> d.concealed = false
        is OutlineDrawable -> d.concealed = false
        else -> {}
      }
    }
    // Also one a box drawable wraps now.
    for (d in faded) d.alpha = 255
    faded.clear()
    view.invalidate()
  }

  private fun hide(d: Drawable?) {
    when (d) {
      null -> {}
      is BoxDrawable -> d.concealed = true
      is OutlineDrawable -> d.concealed = true
      else ->
        if (faded.add(d)) d.alpha = 0
    }
  }

  companion object {
    /** A view with no children of NitroUI's: its own drawing is all of it. */
    fun isLeaf(view: View): Boolean = view !is ViewGroup
  }
}
