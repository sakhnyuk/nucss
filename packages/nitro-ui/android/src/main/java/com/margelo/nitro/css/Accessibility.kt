package com.margelo.nitro.css

import android.os.Build
import android.os.Bundle
import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityEvent
import android.widget.EditText
import android.widget.HorizontalScrollView
import android.widget.ImageView
import android.widget.ScrollView
import android.widget.TextView
import androidx.core.view.AccessibilityDelegateCompat
import androidx.core.view.ViewCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
import androidx.core.view.accessibility.AccessibilityNodeProviderCompat
import com.margelo.nitro.css.a11y.AndroidAccessibilityModel
import com.margelo.nitro.css.a11y.AndroidViewKind
import com.margelo.nitro.css.a11y.ImportantForA11y
import com.margelo.nitro.css.a11y.LiveRegionMode
import com.margelo.nitro.css.a11y.ResolvedAndroidAccessibility
import com.margelo.nitro.css.view.CssViewGroup
import java.util.WeakHashMap

/**
 * Coordinates `view.isEnabled` among independent blockers (`CSS_HIT`, `INERT`, and `DISABLED` on
 * `TextInput`) for non-[CssHitTarget] views so interleaving them never restores a stale value.
 */
internal object InteractionLock {
  const val CSS_HIT = 1 shl 0
  const val INERT = 1 shl 1
  const val DISABLED = 1 shl 2

  private class State(var savedEnabled: Boolean) {
    var reasons: Int = 0
  }

  private val states = WeakHashMap<View, State>()

  fun set(view: View, reason: Int, blocked: Boolean) {
    val existing = states[view]
    if (!blocked) {
      if (existing == null || (existing.reasons and reason) == 0) return
      existing.reasons = existing.reasons and reason.inv()
      if (existing.reasons == 0) {
        view.isEnabled = existing.savedEnabled
        states.remove(view)
      } else {
        view.isEnabled = false
      }
      return
    }
    val s = existing ?: State(view.isEnabled).also { states[view] = it }
    s.reasons = s.reasons or reason
    view.isEnabled = false
  }
}

/**
 * Android View / TalkBack accessibility bridge for all nucss components.
 * State is held in a [WeakHashMap] keyed by [View] and removed when all attributes revert to empty
 * (so recycled `List` cells leave no stale delegates or properties behind).
 */
internal object Accessibility {
  private val states = WeakHashMap<View, State>()

  private class Defaults(view: View) {
    val contentDescription: CharSequence? = view.contentDescription
    val importantForAccessibility: Int = view.importantForAccessibility
    val liveRegion: Int = view.accessibilityLiveRegion
    val isFocusable: Boolean = view.isFocusable
    val isScreenReaderFocusable: Boolean =
      if (Build.VERSION.SDK_INT >= 28) view.isScreenReaderFocusable else false
    val paneTitle: CharSequence? =
      if (Build.VERSION.SDK_INT >= 28) view.accessibilityPaneTitle else null
    val isHeading: Boolean =
      if (Build.VERSION.SDK_INT >= 28) view.isAccessibilityHeading else false
    val stateDescription: CharSequence? =
      if (Build.VERSION.SDK_INT >= 30) view.stateDescription else null
    val descendantFocusability: Int =
      if (view is ViewGroup) view.descendantFocusability else ViewGroup.FOCUS_BEFORE_DESCENDANTS
    val previousDelegate: AccessibilityDelegateCompat? = ViewCompat.getAccessibilityDelegate(view)
  }

  private class State(view: View) {
    val defaults = Defaults(view)
    val model = AndroidAccessibilityModel()
    var resolved: ResolvedAndroidAccessibility? = null
    var delegateInstalled = false
    var inertApplied = false
    var inputDisabledApplied = false
    val delegate = CssAccessibilityDelegate(this)
  }

  private class CssAccessibilityDelegate(
    private val state: State,
  ) : AccessibilityDelegateCompat() {
    override fun sendAccessibilityEvent(host: View, eventType: Int) {
      val prev = state.defaults.previousDelegate
      if (prev != null) prev.sendAccessibilityEvent(host, eventType)
      else super.sendAccessibilityEvent(host, eventType)
    }

    override fun sendAccessibilityEventUnchecked(host: View, event: AccessibilityEvent) {
      val prev = state.defaults.previousDelegate
      if (prev != null) prev.sendAccessibilityEventUnchecked(host, event)
      else super.sendAccessibilityEventUnchecked(host, event)
    }

    override fun dispatchPopulateAccessibilityEvent(host: View, event: AccessibilityEvent): Boolean {
      val prev = state.defaults.previousDelegate
      return prev?.dispatchPopulateAccessibilityEvent(host, event)
        ?: super.dispatchPopulateAccessibilityEvent(host, event)
    }

    override fun onPopulateAccessibilityEvent(host: View, event: AccessibilityEvent) {
      val prev = state.defaults.previousDelegate
      if (prev != null) prev.onPopulateAccessibilityEvent(host, event)
      else super.onPopulateAccessibilityEvent(host, event)
    }

    override fun onInitializeAccessibilityEvent(host: View, event: AccessibilityEvent) {
      val prev = state.defaults.previousDelegate
      if (prev != null) prev.onInitializeAccessibilityEvent(host, event)
      else super.onInitializeAccessibilityEvent(host, event)
    }

    override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfoCompat) {
      val prev = state.defaults.previousDelegate
      if (prev != null) {
        prev.onInitializeAccessibilityNodeInfo(host, info)
      } else {
        super.onInitializeAccessibilityNodeInfo(host, info)
      }
      val r = state.resolved ?: return
      r.className?.let { info.className = it }
      r.roleDescription?.let { info.roleDescription = it }
      if (r.isHeading) info.isHeading = true
      r.stateDescription?.let { info.stateDescription = it }
      r.hintText?.let { info.hintText = it }
      if (r.isEnabled == false) {
        info.isEnabled = false
      }
      if (r.removeClickAction) {
        info.isClickable = false
        info.removeAction(AccessibilityNodeInfoCompat.AccessibilityActionCompat.ACTION_CLICK)
      }
      r.isCheckable?.let { info.isCheckable = it }
      r.isChecked?.let { info.isChecked = it }
      r.isSelected?.let { info.isSelected = it }
      r.range?.let {
        info.rangeInfo = AccessibilityNodeInfoCompat.RangeInfoCompat.obtain(
          AccessibilityNodeInfoCompat.RangeInfoCompat.RANGE_TYPE_FLOAT,
          it.min,
          it.max,
          it.current,
        )
      }
      if (r.isContentInvalid) info.isContentInvalid = true
      r.isEditable?.let { info.isEditable = it }
      if (r.screenReaderFocusable == true) info.isScreenReaderFocusable = true
      r.paneTitle?.let { info.paneTitle = it }
    }

    override fun onRequestSendAccessibilityEvent(
      host: ViewGroup,
      child: View,
      event: AccessibilityEvent,
    ): Boolean {
      val prev = state.defaults.previousDelegate
      return prev?.onRequestSendAccessibilityEvent(host, child, event)
        ?: super.onRequestSendAccessibilityEvent(host, child, event)
    }

    override fun getAccessibilityNodeProvider(host: View): AccessibilityNodeProviderCompat? {
      val prev = state.defaults.previousDelegate
      return prev?.getAccessibilityNodeProvider(host) ?: super.getAccessibilityNodeProvider(host)
    }

    override fun performAccessibilityAction(host: View, action: Int, args: Bundle?): Boolean {
      val prev = state.defaults.previousDelegate
      return prev?.performAccessibilityAction(host, action, args)
        ?: super.performAccessibilityAction(host, action, args)
    }
  }

  fun set(view: View, key: Int, value: String?) {
    if (value == null && !states.containsKey(view)) return
    val s = states.getOrPut(view) { State(view) }
    s.model.set(key, value)
    apply(view, s)
  }

  fun setCssHidden(view: View, hidden: Boolean) {
    if (!hidden && !states.containsKey(view)) return
    val s = states.getOrPut(view) { State(view) }
    if (s.model.cssHidden == hidden) return
    s.model.cssHidden = hidden
    apply(view, s)
  }

  private fun viewKind(view: View): AndroidViewKind = when {
    view is EditText -> AndroidViewKind.INPUT
    view is TextView -> AndroidViewKind.TEXT
    view is ImageView -> AndroidViewKind.IMAGE
    view is ScrollView || view is HorizontalScrollView -> AndroidViewKind.SCROLL
    else -> AndroidViewKind.CONTAINER
  }

  private fun apply(view: View, s: State) {
    if (s.model.isEmpty) {
      restore(view, s)
      states.remove(view)
      return
    }

    val r = s.model.resolve(viewKind(view))
    s.resolved = r

    // Install or clear the AccessibilityDelegate BEFORE writing `importantForAccessibility`:
    // `ViewCompat.setAccessibilityDelegate` promotes `AUTO` to `YES` as a side effect.
    if (r.needsDelegate) {
      if (!s.delegateInstalled) {
        ViewCompat.setAccessibilityDelegate(view, s.delegate)
        s.delegateInstalled = true
      }
    } else if (s.delegateInstalled) {
      clearDelegate(view, s)
    }

    view.contentDescription = r.contentDescription ?: s.defaults.contentDescription
    view.importantForAccessibility = when (r.importantForAccessibility) {
      ImportantForA11y.AUTO -> View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
      ImportantForA11y.YES -> View.IMPORTANT_FOR_ACCESSIBILITY_YES
      ImportantForA11y.NO -> View.IMPORTANT_FOR_ACCESSIBILITY_NO
      ImportantForA11y.NO_HIDE_DESCENDANTS -> View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
      null -> s.defaults.importantForAccessibility
    }
    view.accessibilityLiveRegion = when (r.liveRegion) {
      LiveRegionMode.NONE -> View.ACCESSIBILITY_LIVE_REGION_NONE
      LiveRegionMode.POLITE -> View.ACCESSIBILITY_LIVE_REGION_POLITE
      LiveRegionMode.ASSERTIVE -> View.ACCESSIBILITY_LIVE_REGION_ASSERTIVE
      null -> s.defaults.liveRegion
    }
    if (Build.VERSION.SDK_INT >= 28) {
      view.isAccessibilityHeading = if (r.isHeading) true else s.defaults.isHeading
      view.isScreenReaderFocusable = r.screenReaderFocusable ?: s.defaults.isScreenReaderFocusable
      view.accessibilityPaneTitle = r.paneTitle ?: s.defaults.paneTitle
    }
    if (Build.VERSION.SDK_INT >= 30) {
      view.stateDescription = r.stateDescription ?: s.defaults.stateDescription
    }

    applyInert(view, s, r.blockInteraction)
    applyInputDisabled(view, s, s.model.disabled)
  }

  private fun restore(view: View, s: State) {
    s.resolved = null
    // Restore delegate BEFORE `importantForAccessibility` so restoring a previous delegate does not
    // overwrite `AUTO` with `YES`.
    if (s.delegateInstalled) {
      clearDelegate(view, s)
    }
    view.contentDescription = s.defaults.contentDescription
    view.importantForAccessibility = s.defaults.importantForAccessibility
    view.accessibilityLiveRegion = s.defaults.liveRegion
    view.isFocusable = s.defaults.isFocusable
    if (Build.VERSION.SDK_INT >= 28) {
      view.isAccessibilityHeading = s.defaults.isHeading
      view.isScreenReaderFocusable = s.defaults.isScreenReaderFocusable
      view.accessibilityPaneTitle = s.defaults.paneTitle
    }
    if (Build.VERSION.SDK_INT >= 30) {
      view.stateDescription = s.defaults.stateDescription
    }
    applyInert(view, s, false)
    applyInputDisabled(view, s, false)
  }

  private fun clearDelegate(view: View, s: State) {
    val prev = s.defaults.previousDelegate
    if (prev != null) {
      ViewCompat.setAccessibilityDelegate(view, prev)
    } else {
      // ViewCompat.setAccessibilityDelegate(view, null) replaces an existing AccessibilityDelegateCompat
      // with a fresh empty delegate instead of clearing it; clear the framework delegate directly.
      view.accessibilityDelegate = null
    }
    s.delegateInstalled = false
  }

  private fun applyInert(view: View, s: State, inert: Boolean) {
    val becameInert = inert && !s.inertApplied
    if (view is CssViewGroup) {
      view.isInert = inert
    } else {
      // NitroScrollView checks `if (!isEnabled) return false` in `dispatchTouchEvent`, so setting
      // `isEnabled = false` blocks touches for both the scroll view and its descendants.
      InteractionLock.set(view, InteractionLock.INERT, inert)
    }
    if (view is ViewGroup) {
      if (inert && !s.inertApplied) {
        view.descendantFocusability = ViewGroup.FOCUS_BLOCK_DESCENDANTS
      } else if (!inert && s.inertApplied) {
        view.descendantFocusability = s.defaults.descendantFocusability
      }
    }
    s.inertApplied = inert
    if (becameInert) {
      view.findFocus()?.clearFocus()
      if (view.hasFocus()) view.clearFocus()
    }
  }

  private fun applyInputDisabled(view: View, s: State, disabled: Boolean) {
    if (view !is EditText) return
    val becameDisabled = disabled && !s.inputDisabledApplied
    InteractionLock.set(view, InteractionLock.DISABLED, disabled)
    s.inputDisabledApplied = disabled
    if (becameDisabled) {
      if (view.hasFocus()) view.clearFocus()
    }
  }
}
