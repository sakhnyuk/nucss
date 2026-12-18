package com.margelo.nitro.css

import androidx.annotation.Keep
import com.facebook.proguard.annotations.DoNotStrip
import com.margelo.nitro.renderer.HybridViewSpec

/**
 * Native Android implementation of `CssAccessibility` (`CssAccessibility.nitro.ts`).
 * Keeps no view references; per-view state lives in [Accessibility]'s `WeakHashMap`.
 */
@DoNotStrip
@Keep
class HybridCssAccessibility : HybridCssAccessibilitySpec() {
  override fun set(view: HybridViewSpec, key: Double, value: String?) {
    val android = NodeViews.androidView(view) ?: return
    Accessibility.set(android, key.toInt(), value)
  }

  override fun notifyTextChanged(view: HybridViewSpec) {
    // Android live regions announce text updates natively via `accessibilityLiveRegion`.
  }

  companion object : HybridCssAccessibilitySpec.Companion {
    override fun constructor() = HybridCssAccessibility()
  }
}
