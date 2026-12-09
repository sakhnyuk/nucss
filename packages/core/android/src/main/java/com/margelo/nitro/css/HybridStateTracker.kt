package com.margelo.nitro.css

import android.widget.TextView
import androidx.annotation.Keep
import com.facebook.proguard.annotations.DoNotStrip
import com.margelo.nitro.renderer.HybridViewSpec

/**
 * The Android side of `StateTracker` (src/StateTracker.nitro.ts): the window, a text's
 * min-content width, `:active`, `:hover` and `:focus` (StateObservers). Also where the package's native
 * side starts: the engine's painter is registered when the first tracker is created.
 */
@DoNotStrip
@Keep
class HybridStateTracker : HybridStateTrackerSpec() {
  init {
    NucNative.install()
  }

  override fun track(view: HybridViewSpec) {
    NodeViews.add(view)
    val android = NodeViews.androidView(view) ?: return
    StateObservers.track(android, NodeViews.nodeOf(view))
  }

  override fun observeWindow(view: HybridViewSpec) {
    NodeViews.add(view)
    val android = NodeViews.androidView(view) ?: return
    WindowProbe.attach(android)
  }

  override fun trackFocus(view: HybridViewSpec) {
    NodeViews.add(view)
    val android = NodeViews.androidView(view) ?: return
    StateObservers.trackFocus(android, NodeViews.nodeOf(view))
  }

  override fun setReadOnly(view: HybridViewSpec, readOnly: Boolean) {
    NodeViews.add(view)
    val field = editText(NodeViews.androidView(view) ?: return) ?: return
    // No keyboard on focus: the field still takes focus and selection.
    if (field.showSoftInputOnFocus == !readOnly) return
    field.showSoftInputOnFocus = !readOnly
    if (readOnly && field.hasFocus()) {
      val ime = field.context.getSystemService(android.content.Context.INPUT_METHOD_SERVICE)
        as? android.view.inputmethod.InputMethodManager
      ime?.hideSoftInputFromWindow(field.windowToken, 0)
    }
  }

  /** The text input's EditText: the view itself or one inside it. */
  private fun editText(view: android.view.View): android.widget.EditText? {
    if (view is android.widget.EditText) return view
    if (view is android.view.ViewGroup) {
      for (i in 0 until view.childCount) editText(view.getChildAt(i))?.let { return it }
    }
    return null
  }

  override fun trackMinContent(view: HybridViewSpec) {
    NodeViews.add(view)
    if (NodeViews.androidView(view) !is TextView) return
    NucNative.trackMinContent(NodeViews.nodeOf(view))
  }

  override fun initText(view: HybridViewSpec) {
    NodeViews.add(view)
    val node = NodeViews.nodeOf(view)
    if (NodeViews.androidView(view) is TextView) {
      NucNative.initText(node)
    } else {
      NucNative.initElement(node, 2)
    }
  }

  companion object : HybridStateTrackerSpec.Companion {
    override fun constructor() = HybridStateTracker()
  }
}
