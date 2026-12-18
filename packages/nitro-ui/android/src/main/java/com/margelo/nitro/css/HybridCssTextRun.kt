package com.margelo.nitro.css

import android.view.View
import androidx.annotation.Keep
import com.facebook.proguard.annotations.DoNotStrip
import com.margelo.nitro.css.text.TextContentHolder
import com.margelo.nitro.css.text.adopt
import com.margelo.nitro.css.text.release
import com.margelo.nitro.renderer.AndroidHost
import com.margelo.nitro.renderer.HybridViewSpec
import com.margelo.nitro.renderer.NativeView
import com.margelo.nitro.renderer.ViewOperations
import com.margelo.nitro.renderer.ViewState
import java.lang.ref.WeakReference

/**
 * The native side of `CssTextRun` (src/CssTextRun.nitro.ts): a nested text. A host instance like any view, so that
 * React nests texts through any component, with a layout node of its own (an element for the cascade) and nothing on
 * screen: its view is a placeholder NitroUI's `ViewState` asks for, never attached. Its text (`HybridCssRichText`)
 * draws its characters.
 */
@DoNotStrip
@Keep
class HybridCssTextRun
private constructor(
  override val nativeState: ViewState,
) : HybridCssTextRunSpec(), NativeView, ViewOperations by nativeState, TextContentHolder {
  init {
    nativeState.bind(this)
    NucNative.install()
    NucNative.initElement(NodeViews.nodeOf(this), 7)
  }

  override val runs: MutableList<WeakReference<HybridCssTextRun>> = ArrayList()

  override var content: Array<String> = emptyArray()
    set(value) {
      if (field.contentEquals(value)) return
      field = value
      contentChanged()
    }

  override var slot: Double = 0.0
    set(value) {
      if (field == value) return
      field = value
      contentChanged()
    }

  /** `slot` as an index. */
  internal val position: Int
    get() = if (slot.isFinite() && slot >= 0) slot.toInt() else 0

  override fun contentChanged() {
    (nativeState.parentReference as? TextContentHolder)?.contentChanged()
  }

  override fun appendChild(child: HybridViewSpec) = adopt(child, null, this)

  override fun insertBefore(child: HybridViewSpec, beforeChild: HybridViewSpec) {
    if (child === beforeChild) return
    adopt(child, beforeChild, this)
  }

  override fun removeChild(child: HybridViewSpec) = release(child)

  companion object : HybridCssTextRunSpec.Companion {
    override fun constructor(): HybridCssTextRun = HybridCssTextRun(ViewState(View(AndroidHost.context)))
  }
}
