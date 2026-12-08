package com.margelo.nitro.css.a11y

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class AccessibilityTests {
  @Test
  fun widgetRolesMapClassNameRoleDescriptionAndHeading() {
    val classRoles = mapOf(
      "button" to "android.widget.Button",
      "BUTTON" to "android.widget.Button",
      "img" to "android.widget.ImageView",
      "image" to "android.widget.ImageView",
      "checkbox" to "android.widget.CheckBox",
      "switch" to "android.widget.Switch",
      "radio" to "android.widget.RadioButton",
      "tablist" to "android.widget.TabWidget",
      "progressbar" to "android.widget.ProgressBar",
      "slider" to "android.widget.SeekBar",
      "textbox" to "android.widget.EditText",
      "combobox" to "android.widget.Spinner",
      "menuitemcheckbox" to "android.widget.CheckBox",
      "menuitemradio" to "android.widget.RadioButton",
      "list" to "android.widget.ListView",
      "listbox" to "android.widget.ListView",
      "radiogroup" to "android.widget.RadioGroup",
      "grid" to "android.widget.GridView",
    )
    for ((role, expectedClass) in classRoles) {
      val m = AndroidAccessibilityModel()
      m.set(A11yKey.ROLE, role)
      val r = m.resolve(AndroidViewKind.CONTAINER)
      assertEquals(expectedClass, r.className, "role=$role")
      assertTrue(r.needsDelegate, "role=$role")
    }

    val descRoles = mapOf(
      "link" to "link",
      "tab" to "tab",
      "alert" to "alert",
      "timer" to "timer",
      "summary" to "summary",
      "menuitem" to "menu item",
      "option" to "option",
      "navigation" to "navigation",
      "table" to "table",
    )
    for ((role, expectedDesc) in descRoles) {
      val m = AndroidAccessibilityModel()
      m.set(A11yKey.ROLE, role)
      val r = m.resolve(AndroidViewKind.CONTAINER)
      assertEquals(expectedDesc, r.roleDescription, "role=$role")
      assertTrue(r.needsDelegate, "role=$role")
    }

    val heading = AndroidAccessibilityModel()
    heading.set(A11yKey.ROLE, "heading")
    heading.set(A11yKey.LEVEL, "2")
    val rh = heading.resolve(AndroidViewKind.TEXT)
    assertTrue(rh.isHeading)
    assertEquals("Heading level 2", rh.roleDescription)

    // Explicit aria-roledescription overrides role default.
    heading.set(A11yKey.ROLE_DESCRIPTION, "section title")
    assertEquals("section title", heading.resolve(AndroidViewKind.TEXT).roleDescription)
  }

  @Test
  fun disabledCheckedSelectedExpandedAndBusyStates() {
    val m = AndroidAccessibilityModel()
    m.set(A11yKey.ROLE, "checkbox")
    m.set(A11yKey.CHECKED, "mixed")
    m.set(A11yKey.DISABLED, "true")
    m.set(A11yKey.SELECTED, "true")
    m.set(A11yKey.EXPANDED, "true")
    m.set(A11yKey.BUSY, "true")
    val r = m.resolve(AndroidViewKind.CONTAINER)
    assertEquals(true, r.isCheckable)
    assertEquals(false, r.isChecked)
    assertEquals(false, r.isEnabled)
    assertTrue(r.removeClickAction)
    assertEquals(true, r.isSelected)
    assertEquals("partially checked, expanded, busy", r.stateDescription)

    // Collapsed reports "collapsed" in stateDescription without fake ACTION_EXPAND/ACTION_COLLAPSE.
    m.set(A11yKey.EXPANDED, "false")
    m.set(A11yKey.CHECKED, "true")
    m.set(A11yKey.BUSY, null)
    val r2 = m.resolve(AndroidViewKind.CONTAINER)
    assertEquals(true, r2.isChecked)
    assertEquals("collapsed", r2.stateDescription)

    // Clearing disabled while aria-disabled stays true keeps disabled state.
    m.set(A11yKey.ARIA_DISABLED, "true")
    m.set(A11yKey.DISABLED, null)
    assertEquals(false, m.resolve(AndroidViewKind.CONTAINER).isEnabled)
    m.set(A11yKey.ARIA_DISABLED, "false")
    assertNull(m.resolve(AndroidViewKind.CONTAINER).isEnabled)
  }

  @Test
  fun rangeInfoAndValueText() {
    val m = AndroidAccessibilityModel()
    m.set(A11yKey.ROLE, "slider")
    m.set(A11yKey.VALUE_MIN, "10")
    m.set(A11yKey.VALUE_MAX, "50")
    m.set(A11yKey.VALUE_NOW, "30")
    val r = m.resolve(AndroidViewKind.CONTAINER)
    assertEquals(RangeSpec(10f, 50f, 30f), r.range)
    assertNull(r.stateDescription)

    m.set(A11yKey.VALUE_TEXT, "30 degrees")
    assertEquals("30 degrees", m.resolve(AndroidViewKind.CONTAINER).stateDescription)
  }

  @Test
  fun hiddenInertCssHiddenAndNoneImportance() {
    val hidden = AndroidAccessibilityModel()
    hidden.set(A11yKey.ROLE, "button")
    hidden.set(A11yKey.HIDDEN, "true")
    val rh = hidden.resolve(AndroidViewKind.CONTAINER)
    assertEquals(ImportantForA11y.NO_HIDE_DESCENDANTS, rh.importantForAccessibility)
    assertFalse(rh.blockInteraction)
    assertFalse(rh.needsDelegate)

    val inert = AndroidAccessibilityModel()
    inert.set(A11yKey.ROLE, "button")
    inert.set(A11yKey.INERT, "true")
    val ri = inert.resolve(AndroidViewKind.CONTAINER)
    assertEquals(ImportantForA11y.NO_HIDE_DESCENDANTS, ri.importantForAccessibility)
    assertTrue(ri.blockInteraction)
    assertFalse(ri.needsDelegate)

    val cssHidden = AndroidAccessibilityModel()
    cssHidden.set(A11yKey.ROLE, "button")
    cssHidden.cssHidden = true
    val rc = cssHidden.resolve(AndroidViewKind.CONTAINER)
    assertEquals(ImportantForA11y.NO, rc.importantForAccessibility)
    assertFalse(rc.needsDelegate)

    val noneContainer = AndroidAccessibilityModel()
    noneContainer.set(A11yKey.ROLE, "none")
    val rnc = noneContainer.resolve(AndroidViewKind.CONTAINER)
    assertEquals(ImportantForA11y.NO, rnc.importantForAccessibility)
    assertFalse(rnc.needsDelegate)

    val noneText = AndroidAccessibilityModel()
    noneText.set(A11yKey.ROLE, "none")
    val rnt = noneText.resolve(AndroidViewKind.TEXT)
    assertNull(rnt.importantForAccessibility)
    assertFalse(rnt.needsDelegate)

    val presText = AndroidAccessibilityModel()
    presText.set(A11yKey.ROLE, "presentation")
    val rpt = presText.resolve(AndroidViewKind.TEXT)
    assertNull(rpt.importantForAccessibility)
    assertFalse(rpt.needsDelegate)
  }

  @Test
  fun liveRegionsModalPaneTitleCurrentInvalidAndReadOnly() {
    val alert = AndroidAccessibilityModel()
    alert.set(A11yKey.ROLE, "alert")
    assertEquals(LiveRegionMode.ASSERTIVE, alert.resolve(AndroidViewKind.TEXT).liveRegion)

    val status = AndroidAccessibilityModel()
    status.set(A11yKey.ROLE, "status")
    assertEquals(LiveRegionMode.POLITE, status.resolve(AndroidViewKind.TEXT).liveRegion)

    alert.set(A11yKey.LIVE, "off")
    assertEquals(LiveRegionMode.NONE, alert.resolve(AndroidViewKind.TEXT).liveRegion)

    val dialog = AndroidAccessibilityModel()
    dialog.set(A11yKey.ROLE, "dialog")
    dialog.set(A11yKey.MODAL, "true")
    assertEquals("Dialog", dialog.resolve(AndroidViewKind.CONTAINER).paneTitle)
    dialog.set(A11yKey.LABEL, "Confirm delete")
    assertEquals("Confirm delete", dialog.resolve(AndroidViewKind.CONTAINER).paneTitle)

    val input = AndroidAccessibilityModel()
    input.set(A11yKey.INVALID, "true")
    input.set(A11yKey.REQUIRED, "true")
    input.set(A11yKey.READ_ONLY, "true")
    input.set(A11yKey.CURRENT, "step")
    val rInput = input.resolve(AndroidViewKind.INPUT)
    assertTrue(rInput.isContentInvalid)
    assertEquals("required", rInput.hintText)
    assertEquals(false, rInput.isEditable)
    assertEquals(true, rInput.isSelected)
    assertEquals("current step", rInput.stateDescription)
  }

  @Test
  fun emptyModelNeedsNoDelegateAndReportsIsEmpty() {
    val m = AndroidAccessibilityModel()
    assertTrue(m.isEmpty)
    val r = m.resolve(AndroidViewKind.CONTAINER)
    assertFalse(r.needsDelegate)
    assertNull(r.importantForAccessibility)

    m.set(A11yKey.LABEL, "Close")
    assertFalse(m.isEmpty)
    // Pure contentDescription without delegate-only properties needs no AccessibilityDelegateCompat.
    val rLabel = m.resolve(AndroidViewKind.CONTAINER)
    assertEquals("Close", rLabel.contentDescription)
    assertFalse(rLabel.needsDelegate)

    m.set(A11yKey.LABEL, null)
    assertTrue(m.isEmpty)
  }
}
