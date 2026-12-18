package com.margelo.nitro.css

import android.graphics.Rect
import android.view.MotionEvent
import android.view.View
import android.view.ViewTreeObserver
import android.view.Window
import com.margelo.nitro.renderer.AndroidHost
import com.nucss.paint.HitTarget
import com.nucss.util.WeakRegistry
import java.lang.ref.WeakReference

private const val PRESSED = 1
private const val FOCUSED = 2
private const val HOVER = 16

/**
 * `:active`, `:hover` and `:focus` for the views rules read them on (`StateTracker.track`,
 * `trackFocus`), reported to the engine (`nuc_node_set_state`). The logic of
 * `ios/HybridStateTracker.swift`.
 *
 * Touches are watched without taking any: the activity window's callback is wrapped once, and every
 * event goes on to the window's own callback unchanged, so NitroUI's touch listeners, gestures and
 * scroll views work as before. A touch presses the view it lands on (`HitTarget`: the topmost by the
 * children's Z order, past views that take no presses) and its tracked ancestors, as in a browser,
 * while it stays within a slop of each; it ends on up or cancel, or when a scroll view
 * starts scrolling (as a button's highlight does). Hover follows the pointer's hover events. Focus
 * is the window's focused view being inside a tracked view.
 */
internal object StateObservers {
  /** How far a touch may leave a view and still press it, in dp (UIKit's controls use ~70 pt). */
  private const val SLOP_DP = 70f

  private class Tracked(view: View, val node: Long) {
    val view = WeakReference(view)
    var pressed = false
    var hovered = false
    var focused = false
  }

  /** The tracked views by identity, held weakly: adding one doesn't walk the others (a list of 1000 pressable cards). */
  private val pressTracked = WeakRegistry<View, Tracked>()
  private val focusTracked = WeakRegistry<View, Tracked>()
  private var window: Window? = null
  private val rect = Rect()
  private val location = IntArray(2)

  fun track(view: View, node: Long) {
    if (pressTracked.add(view) { Tracked(view, node) }) attach()
  }

  fun trackFocus(view: View, node: Long) {
    if (focusTracked.add(view) { Tracked(view, node) }) attach()
  }

  /** A text takes touches for its runs ([TextHit]): the window's touches are watched from now on. */
  fun watchTouches() = attach()

  /** Wraps the activity window's callback and listens to its focus and scrolling, once per window. */
  private fun attach() {
    val activity =
      try {
        AndroidHost.activity
      } catch (_: IllegalStateException) {
        return
      }
    val w = activity.window
    if (window === w) return
    window = w
    val inner = w.callback
    if (inner !is Observer) w.callback = Observer(inner)
    val observer = w.decorView.viewTreeObserver
    observer.addOnGlobalFocusChangeListener { _, newFocus -> focusChanged(newFocus) }
    // A scroll view that starts moving under a press ends it.
    observer.addOnScrollChangedListener(
      ViewTreeObserver.OnScrollChangedListener {
        releaseAll()
        TextHit.cancel()
      }
    )
  }

  private class Observer(private val inner: Window.Callback) : Window.Callback by inner {
    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
      touch(event)
      return inner.dispatchTouchEvent(event)
    }

    override fun dispatchGenericMotionEvent(event: MotionEvent): Boolean {
      hover(event)
      return inner.dispatchGenericMotionEvent(event)
    }
  }

  private fun touch(event: MotionEvent) {
    // A text's runs (nested texts): the press and `:active` of the character under the touch.
    TextHit.touch(event) { window?.decorView?.let { HitTarget.at(it, event.rawX, event.rawY) } }
    when (event.actionMasked) {
      MotionEvent.ACTION_DOWN -> {
        // The view the press lands on: a tracked view is pressed when it is that view or one of its ancestors, as
        // CSS's `:active` follows the hit target (a view under an overlay is not pressed).
        val target = window?.decorView?.let { HitTarget.at(it, event.rawX, event.rawY) }
        pressTracked.forEach { t -> set(t, PRESSED, onChain(t, target) && contains(t, event.rawX, event.rawY, 0f)) }
      }
      MotionEvent.ACTION_MOVE ->
        pressTracked.forEach { t -> if (t.pressed) set(t, PRESSED, contains(t, event.rawX, event.rawY, SLOP_DP)) }
      MotionEvent.ACTION_UP,
      MotionEvent.ACTION_CANCEL -> releaseAll()
    }
  }

  private fun hover(event: MotionEvent) {
    when (event.actionMasked) {
      MotionEvent.ACTION_HOVER_ENTER,
      MotionEvent.ACTION_HOVER_MOVE -> {
        val target = window?.decorView?.let { HitTarget.at(it, event.rawX, event.rawY) }
        pressTracked.forEach { t -> set(t, HOVER, onChain(t, target) && contains(t, event.rawX, event.rawY, 0f)) }
      }
      MotionEvent.ACTION_HOVER_EXIT -> pressTracked.forEach { t -> set(t, HOVER, false) }
    }
  }

  private fun releaseAll() {
    pressTracked.forEach { t -> if (t.pressed) set(t, PRESSED, false) }
  }

  private fun focusChanged(focus: View?) {
    focusTracked.forEach { t ->
      val view = t.view.get() ?: return@forEach
      set(t, FOCUSED, focus != null && (focus === view || isInside(focus, view)))
    }
  }

  /** Whether the tracked view is `target` or one of its ancestors. */
  private fun onChain(t: Tracked, target: View?): Boolean {
    val view = t.view.get() ?: return false
    return target != null && (target === view || isInside(target, view))
  }

  private fun isInside(child: View, ancestor: View): Boolean {
    var p = child.parent
    while (p != null) {
      if (p === ancestor) return true
      p = p.parent
    }
    return false
  }

  /** Whether the screen point is in the view's on-screen box grown by `slop` dp. */
  private fun contains(t: Tracked, x: Float, y: Float, slop: Float): Boolean {
    val view = t.view.get() ?: return false
    if (!view.isAttachedToWindow || !view.isShown) return false
    view.getLocationOnScreen(location)
    val grow = slop * view.resources.displayMetrics.density
    rect.set(location[0], location[1], location[0] + view.width, location[1] + view.height)
    return x >= rect.left - grow && x < rect.right + grow && y >= rect.top - grow && y < rect.bottom + grow
  }

  private fun set(t: Tracked, bit: Int, on: Boolean) {
    val current =
      when (bit) {
        PRESSED -> t.pressed
        HOVER -> t.hovered
        else -> t.focused
      }
    if (current == on || t.view.get() == null) return
    when (bit) {
      PRESSED -> t.pressed = on
      HOVER -> t.hovered = on
      else -> t.focused = on
    }
    NucNative.setNodeState(t.node, bit, on)
  }
}
