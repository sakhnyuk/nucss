package com.margelo.nitro.css

import android.util.LongSparseArray
import android.view.View
import android.view.ViewGroup
import android.widget.TextView
import com.margelo.nitro.renderer.AndroidHost
import com.margelo.nitro.renderer.HybridViewSpec
import com.margelo.nitro.renderer.NativeView
import com.margelo.nitro.renderer.ViewState
import java.lang.ref.WeakReference

/**
 * Finds the Android view of an engine node. On Android NitroUI binds a node's frames to its own C++
 * object, not to the view (unlike iOS), so the engine addresses the painter by node and this maps
 * the node back: every NitroUI view has a [ViewState] as its tag, whose `layoutNodePtr` is its node.
 *
 * The package's views are added when created; a node not known yet (one of NitroUI's own views a
 * CSS rule reaches) is found by indexing the views of the app's windows: the activity's, and every
 * window one of the package's views was attached to (a sheet is a dialog with a window of its own).
 * A node address can be reused after its node is gone, so every hit is checked against the view's
 * current node.
 */
internal object NodeViews {
  private val views = LongSparseArray<WeakReference<View>>()
  /** The root views of the windows the package's views were attached to, besides the activity's. */
  private val roots = ArrayList<WeakReference<View>>()
  private var pruneAt = 256
  private var batchDepth = 0
  private var indexedInBatch = false

  fun nodeOf(view: HybridViewSpec): Long = view.layoutNodePtr.toRawBits()

  fun androidView(view: HybridViewSpec): View? = (view as? NativeView)?.nativeState?.view

  fun add(view: HybridViewSpec) {
    val android = androidView(view) ?: return
    put(nodeOf(view), android)
  }

  /** Limits window re-indexing to at most once during a paint batch (re-entrancy safe). */
  fun beginBatch() {
    if (batchDepth++ == 0) indexedInBatch = false
  }

  fun endBatch() {
    if (batchDepth > 0 && --batchDepth == 0) indexedInBatch = false
  }

  fun view(node: Long): View? {
    current(node)?.let { return it }
    if (batchDepth > 0 && indexedInBatch) return null
    if (batchDepth > 0) indexedInBatch = true
    index()
    return current(node)
  }

  /** One of the package's views is in a window now: that window's views are indexed too. */
  fun attached(view: View) {
    val root = view.rootView
    for (i in 0 until roots.size) {
      if (roots[i].get() === root) return
    }
    for (i in roots.size - 1 downTo 0) {
      if (roots[i].get()?.isAttachedToWindow != true) roots.removeAt(i)
    }
    roots.add(WeakReference(root))
  }

  fun textView(node: Long): TextView? = view(node) as? TextView

  private fun current(node: Long): View? {
    val view = views.get(node)?.get() ?: return null
    val state = view.tag as? ViewState ?: return null
    if (state.layoutNodePtr.toRawBits() != node) {
      views.remove(node)
      return null
    }
    return view
  }

  private fun put(node: Long, view: View) {
    views.put(node, WeakReference(view))
    if (views.size() >= pruneAt) {
      for (i in views.size() - 1 downTo 0) {
        if (views.valueAt(i).get() == null) views.removeAt(i)
      }
      pruneAt = maxOf(256, views.size() * 2)
    }
  }

  /** Indexes every NitroUI view of the activity's window and of the other windows the package's views are in. */
  private fun index() {
    val activity =
      try {
        AndroidHost.activity.window.decorView
      } catch (_: IllegalStateException) {
        null
      }
    activity?.let(::walk)
    for (i in 0 until roots.size) {
      val root = roots[i].get() ?: continue
      if (root !== activity && root.isAttachedToWindow) walk(root)
    }
  }

  private fun walk(view: View) {
    val state = view.tag as? ViewState
    if (state != null) put(state.layoutNodePtr.toRawBits(), view)
    if (view is ViewGroup) for (i in 0 until view.childCount) walk(view.getChildAt(i))
  }
}
