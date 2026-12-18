package com.margelo.nitro.css.a11y

/** Numeric keys matching `A11yKey` in `packages/nitro-ui/src/accessibility.ts`. */
object A11yKey {
  const val ROLE = 1
  const val LABEL = 2
  const val DESCRIPTION = 3
  const val ROLE_DESCRIPTION = 4
  const val HIDDEN = 5
  const val DISABLED = 6
  const val ARIA_DISABLED = 7
  const val INERT = 8
  const val CHECKED = 9
  const val SELECTED = 10
  const val PRESSED = 11
  const val EXPANDED = 12
  const val BUSY = 13
  const val LIVE = 14
  const val ATOMIC = 15
  const val MODAL = 16
  const val VALUE_MIN = 17
  const val VALUE_MAX = 18
  const val VALUE_NOW = 19
  const val VALUE_TEXT = 20
  const val LEVEL = 21
  const val CURRENT = 22
  const val INVALID = 23
  const val REQUIRED = 24
  const val READ_ONLY = 25
  const val ARIA_READ_ONLY = 26
  const val PLACEHOLDER = 27
}

enum class ImportantForA11y {
  AUTO,
  YES,
  NO,
  NO_HIDE_DESCENDANTS,
}

enum class LiveRegionMode {
  NONE,
  POLITE,
  ASSERTIVE,
}

enum class AndroidViewKind {
  CONTAINER,
  TEXT,
  IMAGE,
  SCROLL,
  INPUT,
}

data class RangeSpec(
  val min: Float,
  val max: Float,
  val current: Float,
)

data class ResolvedAndroidAccessibility(
  val className: String? = null,
  val roleDescription: String? = null,
  val isHeading: Boolean = false,
  val contentDescription: String? = null,
  val stateDescription: String? = null,
  val hintText: String? = null,
  val isEnabled: Boolean? = null,
  val removeClickAction: Boolean = false,
  val isCheckable: Boolean? = null,
  val isChecked: Boolean? = null,
  val isSelected: Boolean? = null,
  val range: RangeSpec? = null,
  val isContentInvalid: Boolean = false,
  val isEditable: Boolean? = null,
  val paneTitle: String? = null,
  val importantForAccessibility: ImportantForA11y? = null,
  val liveRegion: LiveRegionMode? = null,
  val screenReaderFocusable: Boolean? = null,
  val blockInteraction: Boolean = false,
  val needsDelegate: Boolean = false,
)

/**
 * Pure platform-independent Android accessibility model, unit-tested in `packages/nitro-ui/android/jvm-tests`.
 */
class AndroidAccessibilityModel {
  var role: String? = null
  var label: String? = null
  var description: String? = null
  var roleDescription: String? = null
  var hidden: String? = null
  var disabled: Boolean = false
  var ariaDisabled: String? = null
  var inert: Boolean = false
  var checked: String? = null
  var selected: String? = null
  var pressed: String? = null
  var expanded: String? = null
  var busy: String? = null
  var live: String? = null
  var atomic: String? = null
  var modal: String? = null
  var valueMin: String? = null
  var valueMax: String? = null
  var valueNow: String? = null
  var valueText: String? = null
  var level: String? = null
  var current: String? = null
  var invalid: String? = null
  var required: String? = null
  var readOnly: Boolean = false
  var ariaReadOnly: String? = null
  var placeholder: String? = null
  var cssHidden: Boolean = false

  fun set(key: Int, value: String?) {
    when (key) {
      A11yKey.ROLE -> role = value
      A11yKey.LABEL -> label = value
      A11yKey.DESCRIPTION -> description = value
      A11yKey.ROLE_DESCRIPTION -> roleDescription = value
      A11yKey.HIDDEN -> hidden = value
      A11yKey.DISABLED -> disabled = (value == "true")
      A11yKey.ARIA_DISABLED -> ariaDisabled = value
      A11yKey.INERT -> inert = (value == "true")
      A11yKey.CHECKED -> checked = value
      A11yKey.SELECTED -> selected = value
      A11yKey.PRESSED -> pressed = value
      A11yKey.EXPANDED -> expanded = value
      A11yKey.BUSY -> busy = value
      A11yKey.LIVE -> live = value
      A11yKey.ATOMIC -> atomic = value
      A11yKey.MODAL -> modal = value
      A11yKey.VALUE_MIN -> valueMin = value
      A11yKey.VALUE_MAX -> valueMax = value
      A11yKey.VALUE_NOW -> valueNow = value
      A11yKey.VALUE_TEXT -> valueText = value
      A11yKey.LEVEL -> level = value
      A11yKey.CURRENT -> current = value
      A11yKey.INVALID -> invalid = value
      A11yKey.REQUIRED -> required = value
      A11yKey.READ_ONLY -> readOnly = (value == "true")
      A11yKey.ARIA_READ_ONLY -> ariaReadOnly = value
      A11yKey.PLACEHOLDER -> placeholder = value
    }
  }

  val isEmpty: Boolean
    get() = role == null && label == null && description == null && roleDescription == null &&
      hidden == null && !disabled && ariaDisabled == null && !inert &&
      checked == null && selected == null && pressed == null && expanded == null &&
      busy == null && live == null && atomic == null && modal == null &&
      valueMin == null && valueMax == null && valueNow == null && valueText == null &&
      level == null && current == null && invalid == null && required == null &&
      !readOnly && ariaReadOnly == null && placeholder == null && !cssHidden

  private fun normalized(s: String?): String? = s?.trim()?.lowercase()?.takeIf { it.isNotEmpty() }

  fun resolve(kind: AndroidViewKind): ResolvedAndroidAccessibility {
    val isAriaHidden = normalized(hidden) == "true"
    if (isAriaHidden || inert) {
      return ResolvedAndroidAccessibility(
        importantForAccessibility = ImportantForA11y.NO_HIDE_DESCENDANTS,
        blockInteraction = inert,
        needsDelegate = false,
      )
    }
    if (cssHidden) {
      return ResolvedAndroidAccessibility(
        importantForAccessibility = ImportantForA11y.NO,
        needsDelegate = false,
      )
    }

    val roleLower = normalized(role)
    if (roleLower == "none" || roleLower == "presentation") {
      return ResolvedAndroidAccessibility(
        // TextView defaults to IMPORTANT_FOR_ACCESSIBILITY_YES; keep its default so plain text stays
        // readable by TalkBack while stripping any extra role delegate.
        importantForAccessibility =
          if (kind == AndroidViewKind.TEXT) null else ImportantForA11y.NO,
        needsDelegate = false,
      )
    }

    var className: String? = null
    var defaultRoleDesc: String? = null
    var isHeading = false
    var isCheckable: Boolean? = null
    var screenReaderFocusable: Boolean? = null
    var implicitLive: LiveRegionMode? = null
    var paneTitle: String? = null

    when (roleLower) {
      "button" -> {
        className = "android.widget.Button"
        screenReaderFocusable = true
      }
      "link" -> {
        defaultRoleDesc = "link"
        screenReaderFocusable = true
      }
      "heading", "header" -> {
        isHeading = true
        screenReaderFocusable = true
        val lvl = normalized(level)?.toIntOrNull()
        if (lvl != null && lvl in 1..6) {
          defaultRoleDesc = "Heading level $lvl"
        }
      }
      "img", "image" -> {
        className = "android.widget.ImageView"
      }
      "checkbox", "menuitemcheckbox" -> {
        className = "android.widget.CheckBox"
        isCheckable = true
        screenReaderFocusable = true
      }
      "switch" -> {
        className = "android.widget.Switch"
        isCheckable = true
        screenReaderFocusable = true
      }
      "radio", "menuitemradio" -> {
        className = "android.widget.RadioButton"
        isCheckable = true
        screenReaderFocusable = true
      }
      "tab" -> {
        defaultRoleDesc = "tab"
        screenReaderFocusable = true
      }
      "tablist" -> {
        className = "android.widget.TabWidget"
      }
      "progressbar" -> {
        className = "android.widget.ProgressBar"
      }
      "slider" -> {
        className = "android.widget.SeekBar"
        screenReaderFocusable = true
      }
      "spinbutton" -> {
        className = "android.widget.EditText"
        defaultRoleDesc = "spin button"
      }
      "searchbox" -> {
        className = "android.widget.EditText"
        defaultRoleDesc = "search"
      }
      "textbox" -> {
        className = "android.widget.EditText"
      }
      "combobox" -> {
        className = "android.widget.Spinner"
        screenReaderFocusable = true
      }
      "alert" -> {
        defaultRoleDesc = "alert"
        implicitLive = LiveRegionMode.ASSERTIVE
      }
      "status" -> {
        implicitLive = LiveRegionMode.POLITE
      }
      "timer" -> {
        defaultRoleDesc = "timer"
      }
      "summary" -> {
        defaultRoleDesc = "summary"
      }
      "menuitem" -> {
        defaultRoleDesc = "menu item"
        screenReaderFocusable = true
      }
      "option" -> {
        defaultRoleDesc = "option"
        screenReaderFocusable = true
      }
      "navigation", "main", "banner", "contentinfo", "complementary", "search", "region", "form" -> {
        defaultRoleDesc = roleLower
      }
      "list", "listbox" -> {
        className = "android.widget.ListView"
      }
      "menu", "menubar", "tree" -> {
        defaultRoleDesc = roleLower
      }
      "radiogroup" -> {
        className = "android.widget.RadioGroup"
      }
      "dialog", "alertdialog" -> {
        defaultRoleDesc = roleLower
        if (label != null) paneTitle = label
      }
      "group", "toolbar", "tabpanel", "article", "feed", "listitem", "treeitem" -> {
        defaultRoleDesc = roleLower
      }
      "grid" -> {
        className = "android.widget.GridView"
      }
      "table" -> {
        defaultRoleDesc = "table"
      }
      "separator", "scrollbar" -> {}
      else -> {}
    }

    val resolvedRoleDesc = roleDescription?.takeIf { it.isNotEmpty() } ?: defaultRoleDesc

    // States.
    val isDisabled = disabled || normalized(ariaDisabled) == "true"
    val isEnabled: Boolean? = if (isDisabled) false else null
    val removeClickAction = isDisabled

    val stateParts = ArrayList<String>(4)

    var range: RangeSpec? = null
    val nowVal = normalized(valueNow)?.toFloatOrNull()
    if (nowVal != null && nowVal.isFinite()) {
      val minVal = normalized(valueMin)?.toFloatOrNull()?.takeIf { it.isFinite() } ?: 0f
      val rawMax = normalized(valueMax)?.toFloatOrNull()?.takeIf { it.isFinite() } ?: 100f
      val maxVal = if (rawMax >= minVal) rawMax else minVal
      range = RangeSpec(minVal, maxVal, nowVal)
    }
    if (!valueText.isNullOrEmpty()) {
      stateParts.add(valueText!!)
    }

    var isChecked: Boolean? = null
    when (normalized(checked)) {
      "true" -> {
        isCheckable = true
        isChecked = true
      }
      "false" -> {
        isCheckable = true
        isChecked = false
      }
      "mixed" -> {
        isCheckable = true
        isChecked = false
        stateParts.add("partially checked")
      }
    }

    when (normalized(pressed)) {
      "true" -> {
        isCheckable = true
        isChecked = true
      }
      "false" -> {
        isCheckable = true
        isChecked = false
      }
      "mixed" -> {
        isCheckable = true
        isChecked = false
        stateParts.add("mixed")
      }
    }

    var isSelected: Boolean? = when (normalized(selected)) {
      "true" -> true
      "false" -> false
      else -> null
    }

    val currentLower = normalized(current)
    if (currentLower != null && currentLower != "false") {
      isSelected = true
      if (currentLower in setOf("page", "step", "location", "date", "time")) {
        stateParts.add("current $currentLower")
      }
    }

    when (normalized(expanded)) {
      "true" -> stateParts.add("expanded")
      "false" -> stateParts.add("collapsed")
    }

    if (normalized(busy) == "true") {
      stateParts.add("busy")
    }

    val stateDescription = if (stateParts.isEmpty()) null else stateParts.joinToString(", ")

    // Hint text.
    val hintParts = ArrayList<String>(2)
    if (!description.isNullOrEmpty()) {
      hintParts.add(description!!)
    } else {
      if (kind != AndroidViewKind.INPUT && !placeholder.isNullOrEmpty()) {
        hintParts.add(placeholder!!)
      }
      if (normalized(required) == "true") {
        hintParts.add("required")
      }
    }
    val hintText = if (hintParts.isEmpty()) null else hintParts.joinToString(", ")

    val invalidLower = normalized(invalid)
    val isContentInvalid = invalidLower != null && invalidLower != "false"

    val isReadOnly = readOnly || normalized(ariaReadOnly) == "true"
    val isEditable: Boolean? =
      if (isReadOnly && (kind == AndroidViewKind.INPUT || roleLower == "textbox" || roleLower == "searchbox")) {
        false
      } else {
        null
      }

    // Modal pane title.
    if (normalized(modal) == "true") {
      paneTitle = label?.takeIf { it.isNotEmpty() } ?: "Dialog"
    }

    // Live region.
    val liveRegion = when (normalized(live)) {
      "assertive" -> LiveRegionMode.ASSERTIVE
      "polite" -> LiveRegionMode.POLITE
      "off" -> LiveRegionMode.NONE
      else -> implicitLive
    }

    val needsDelegate =
      className != null ||
        resolvedRoleDesc != null ||
        isHeading ||
        stateDescription != null ||
        hintText != null ||
        isEnabled != null ||
        removeClickAction ||
        isCheckable != null ||
        isChecked != null ||
        isSelected != null ||
        range != null ||
        isContentInvalid ||
        isEditable != null

    val important: ImportantForA11y? =
      if (label != null || screenReaderFocusable == true || isHeading || resolvedRoleDesc != null || className != null || paneTitle != null || liveRegion != null) {
        ImportantForA11y.YES
      } else {
        null
      }

    return ResolvedAndroidAccessibility(
      className = className,
      roleDescription = resolvedRoleDesc,
      isHeading = isHeading,
      contentDescription = label,
      stateDescription = stateDescription,
      hintText = hintText,
      isEnabled = isEnabled,
      removeClickAction = removeClickAction,
      isCheckable = isCheckable,
      isChecked = isChecked,
      isSelected = isSelected,
      range = range,
      isContentInvalid = isContentInvalid,
      isEditable = isEditable,
      paneTitle = paneTitle,
      importantForAccessibility = important,
      liveRegion = liveRegion,
      screenReaderFocusable = screenReaderFocusable,
      blockInteraction = false,
      needsDelegate = needsDelegate,
    )
  }
}
