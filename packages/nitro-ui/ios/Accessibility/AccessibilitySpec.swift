// Platform-independent iOS accessibility resolution: no UIKit imports, compiled and unit-tested
// on macOS via `scripts/paint-tests-macos.sh` as well as in the iOS NitroCss target.

/// Numeric keys matching `A11yKey` in `packages/nitro-ui/src/accessibility.ts`.
enum A11yKey: Int {
  case role = 1
  case label = 2
  case description = 3
  case roleDescription = 4
  case hidden = 5
  case disabled = 6
  case ariaDisabled = 7
  case inert = 8
  case checked = 9
  case selected = 10
  case pressed = 11
  case expanded = 12
  case busy = 13
  case live = 14
  case atomic = 15
  case modal = 16
  case valueMin = 17
  case valueMax = 18
  case valueNow = 19
  case valueText = 20
  case level = 21
  case current = 22
  case invalid = 23
  case required = 24
  case readOnly = 25
  case ariaReadOnly = 26
  case placeholder = 27
}

/// Platform-independent bitmask mirroring the UIAccessibilityTraits mapped by nucss.
struct A11yTraits: OptionSet, Equatable {
  let rawValue: UInt32
  static let button            = A11yTraits(rawValue: 1 << 0)
  static let link              = A11yTraits(rawValue: 1 << 1)
  static let header            = A11yTraits(rawValue: 1 << 2)
  static let image             = A11yTraits(rawValue: 1 << 3)
  static let selected          = A11yTraits(rawValue: 1 << 4)
  static let notEnabled        = A11yTraits(rawValue: 1 << 5)
  static let adjustable        = A11yTraits(rawValue: 1 << 6)
  static let updatesFrequently = A11yTraits(rawValue: 1 << 7)
  static let searchField       = A11yTraits(rawValue: 1 << 8)
  static let summaryElement    = A11yTraits(rawValue: 1 << 9)
  static let tabBar            = A11yTraits(rawValue: 1 << 10)
  static let staticText        = A11yTraits(rawValue: 1 << 11)
}

enum A11yContainerType: Equatable {
  case none
  case dataTable
  case list
  case landmark
  case semanticGroup
}

enum A11yLiveMode: Equatable {
  case off
  case polite
  case assertive
}

enum A11yViewKind: Equatable {
  case container
  case text
  case image
  case scroll
  case input
}

struct AccessibilityDefaults: Equatable {
  var isElement: Bool
  var traits: A11yTraits
  var elementsHidden: Bool
  var viewIsModal: Bool
  var containerType: A11yContainerType
}

struct ResolvedAccessibility: Equatable {
  var isElement: Bool
  var elementsHidden: Bool
  var viewIsModal: Bool
  var containerType: A11yContainerType
  var traits: A11yTraits
  var label: String?
  var hint: String?
  var value: String?
  var live: A11yLiveMode
  var blockInteraction: Bool
  var overridesIsElement: Bool
  var overridesTraits: Bool
  var overridesContainerType: Bool
  var overridesViewIsModal: Bool
}

/// Raw accessibility attributes stored per view, resolved into UIKit properties by `resolve(...)`.
struct AccessibilityModel: Equatable {
  var role: String?
  var label: String?
  var description: String?
  var roleDescription: String?
  var hidden: String?
  var disabled: Bool = false
  var ariaDisabled: String?
  var inert: Bool = false
  var checked: String?
  var selected: String?
  var pressed: String?
  var expanded: String?
  var busy: String?
  var live: String?
  var atomic: String?
  var modal: String?
  var valueMin: String?
  var valueMax: String?
  var valueNow: String?
  var valueText: String?
  var level: String?
  var current: String?
  var invalid: String?
  var required: String?
  var readOnly: Bool = false
  var ariaReadOnly: String?
  var placeholder: String?
  var cssHidden: Bool = false

  mutating func set(_ key: A11yKey, value: String?) {
    switch key {
    case .role: role = value
    case .label: label = value
    case .description: description = value
    case .roleDescription: roleDescription = value
    case .hidden: hidden = value
    case .disabled: disabled = (value == "true")
    case .ariaDisabled: ariaDisabled = value
    case .inert: inert = (value == "true")
    case .checked: checked = value
    case .selected: selected = value
    case .pressed: pressed = value
    case .expanded: expanded = value
    case .busy: busy = value
    case .live: live = value
    case .atomic: atomic = value
    case .modal: modal = value
    case .valueMin: valueMin = value
    case .valueMax: valueMax = value
    case .valueNow: valueNow = value
    case .valueText: valueText = value
    case .level: level = value
    case .current: current = value
    case .invalid: invalid = value
    case .required: required = value
    case .readOnly: readOnly = (value == "true")
    case .ariaReadOnly: ariaReadOnly = value
    case .placeholder: placeholder = value
    }
  }

  var isEmpty: Bool {
    role == nil && label == nil && description == nil && roleDescription == nil &&
    hidden == nil && !disabled && ariaDisabled == nil && !inert &&
    checked == nil && selected == nil && pressed == nil && expanded == nil &&
    busy == nil && live == nil && atomic == nil && modal == nil &&
    valueMin == nil && valueMax == nil && valueNow == nil && valueText == nil &&
    level == nil && current == nil && invalid == nil && required == nil &&
    !readOnly && ariaReadOnly == nil && placeholder == nil && !cssHidden
  }

  private static func asciiLowerTrimmed(_ s: String?) -> String? {
    guard let s else { return nil }
    var start = s.startIndex
    var end = s.endIndex
    while start < end && (s[start] == " " || s[start] == "\t" || s[start] == "\n" || s[start] == "\r") {
      start = s.index(after: start)
    }
    while end > start {
      let prev = s.index(before: end)
      if s[prev] == " " || s[prev] == "\t" || s[prev] == "\n" || s[prev] == "\r" {
        end = prev
      } else {
        break
      }
    }
    return start < end ? String(s[start..<end]).lowercased() : nil
  }

  private static func formatNumber(_ v: Double) -> String {
    if v.rounded() == v && abs(v) < 1e15 {
      return String(Int64(v))
    }
    return String(v)
  }

  func resolve(
    kind: A11yViewKind,
    defaults: AccessibilityDefaults,
    hasAccessibleChild: Bool
  ) -> ResolvedAccessibility {
    let isAriaHidden = Self.asciiLowerTrimmed(hidden) == "true"
    let isSubtreeHidden = isAriaHidden || inert
    if isSubtreeHidden {
      return ResolvedAccessibility(
        isElement: false,
        elementsHidden: true,
        viewIsModal: false,
        containerType: .none,
        traits: [],
        label: nil,
        hint: nil,
        value: nil,
        live: .off,
        blockInteraction: inert,
        overridesIsElement: true,
        overridesTraits: false,
        overridesContainerType: false,
        overridesViewIsModal: false
      )
    }
    if cssHidden {
      return ResolvedAccessibility(
        isElement: false,
        elementsHidden: false,
        viewIsModal: false,
        containerType: .none,
        traits: [],
        label: nil,
        hint: nil,
        value: nil,
        live: .off,
        blockInteraction: false,
        overridesIsElement: true,
        overridesTraits: false,
        overridesContainerType: false,
        overridesViewIsModal: false
      )
    }

    let roleLower = Self.asciiLowerTrimmed(role)
    if roleLower == "none" || roleLower == "presentation" {
      if kind == .text {
        return ResolvedAccessibility(
          isElement: defaults.isElement,
          elementsHidden: false,
          viewIsModal: false,
          containerType: .none,
          traits: defaults.traits,
          label: nil,
          hint: nil,
          value: nil,
          live: .off,
          blockInteraction: false,
          overridesIsElement: false,
          overridesTraits: false,
          overridesContainerType: false,
          overridesViewIsModal: false
        )
      }
      return ResolvedAccessibility(
        isElement: false,
        elementsHidden: false,
        viewIsModal: false,
        containerType: .none,
        traits: [],
        label: nil,
        hint: nil,
        value: nil,
        live: .off,
        blockInteraction: false,
        overridesIsElement: true,
        overridesTraits: true,
        overridesContainerType: true,
        overridesViewIsModal: false
      )
    }

    var isElement = defaults.isElement
    var traits = defaults.traits
    var containerType = defaults.containerType
    var implicitLive: A11yLiveMode = .off
    var overridesIsElement = false
    var overridesTraits = false
    var overridesContainerType = false

    if let r = roleLower {
      switch r {
      case "button", "checkbox", "switch", "radio", "tab", "combobox",
           "menuitem", "menuitemcheckbox", "menuitemradio", "option":
        isElement = true
        traits = [.button]
        containerType = .none
        overridesIsElement = true
        overridesTraits = true
        overridesContainerType = true
      case "link":
        isElement = true
        traits = [.link]
        containerType = .none
        overridesIsElement = true
        overridesTraits = true
        overridesContainerType = true
      case "heading", "header":
        isElement = true
        traits = [.header]
        containerType = .none
        overridesIsElement = true
        overridesTraits = true
        overridesContainerType = true
      case "img", "image":
        isElement = true
        traits = [.image]
        containerType = .none
        overridesIsElement = true
        overridesTraits = true
        overridesContainerType = true
      case "progressbar", "timer":
        isElement = true
        traits = [.updatesFrequently]
        containerType = .none
        overridesIsElement = true
        overridesTraits = true
        overridesContainerType = true
      case "slider", "spinbutton":
        isElement = true
        traits = [.adjustable]
        containerType = .none
        overridesIsElement = true
        overridesTraits = true
        overridesContainerType = true
      case "searchbox":
        isElement = true
        traits = [.searchField]
        containerType = .none
        overridesIsElement = true
        overridesTraits = true
        overridesContainerType = true
      case "textbox":
        isElement = true
        containerType = .none
        overridesIsElement = true
        overridesContainerType = true
      case "alert":
        isElement = true
        containerType = .none
        overridesIsElement = true
        overridesContainerType = true
        if kind != .text {
          traits = []
          overridesTraits = true
        }
        implicitLive = .assertive
      case "status":
        isElement = true
        containerType = .none
        overridesIsElement = true
        overridesContainerType = true
        if kind != .text {
          traits = []
          overridesTraits = true
        }
        implicitLive = .polite
      case "summary":
        isElement = true
        traits = [.summaryElement]
        containerType = .none
        overridesIsElement = true
        overridesTraits = true
        overridesContainerType = true
      case "tablist":
        isElement = false
        traits = [.tabBar]
        containerType = .list
        overridesIsElement = true
        overridesTraits = true
        overridesContainerType = true
      case "navigation", "main", "banner", "contentinfo", "complementary", "search", "region", "form":
        isElement = false
        traits = []
        containerType = .landmark
        overridesIsElement = true
        overridesTraits = true
        overridesContainerType = true
      case "list", "menu", "menubar", "listbox", "tree":
        isElement = false
        traits = []
        containerType = .list
        overridesIsElement = true
        overridesTraits = true
        overridesContainerType = true
      case "group", "radiogroup", "toolbar", "dialog", "alertdialog", "tabpanel",
           "article", "feed", "listitem", "treeitem":
        isElement = false
        traits = []
        containerType = .semanticGroup
        overridesIsElement = true
        overridesTraits = true
        overridesContainerType = true
      case "table", "grid":
        isElement = false
        traits = []
        containerType = .dataTable
        overridesIsElement = true
        overridesTraits = true
        overridesContainerType = true
      case "separator", "scrollbar":
        isElement = false
        traits = []
        containerType = .none
        overridesIsElement = true
        overridesTraits = true
        overridesContainerType = true
      default:
        break
      }
    } else {
      switch kind {
      case .text, .input:
        break
      case .image:
        if label != nil {
          isElement = true
          traits.insert(.image)
          overridesIsElement = true
          overridesTraits = true
        }
      case .scroll:
        if label != nil {
          isElement = false
          containerType = .semanticGroup
          overridesIsElement = true
          overridesContainerType = true
        }
      case .container:
        if label != nil {
          overridesIsElement = true
          if !hasAccessibleChild {
            isElement = true
          } else {
            isElement = false
            containerType = .semanticGroup
            overridesContainerType = true
          }
        }
      }
    }

    // States -> traits.
    let ariaDisabledLower = Self.asciiLowerTrimmed(ariaDisabled)
    let isDisabled = disabled || ariaDisabledLower == "true"
    if isDisabled {
      traits.insert(.notEnabled)
      overridesTraits = true
    } else if ariaDisabledLower == "false" {
      traits.remove(.notEnabled)
      overridesTraits = true
    }

    let selectedLower = Self.asciiLowerTrimmed(selected)
    let pressedLower = Self.asciiLowerTrimmed(pressed)
    let currentLower = Self.asciiLowerTrimmed(current)
    let isCurrent = currentLower != nil && currentLower != "false"
    if selectedLower == "true" || pressedLower == "true" || isCurrent {
      traits.insert(.selected)
      overridesTraits = true
    } else if selectedLower == "false" || pressedLower == "false" {
      traits.remove(.selected)
      overridesTraits = true
    }

    let isBusy = Self.asciiLowerTrimmed(busy) == "true"
    if isBusy {
      traits.insert(.updatesFrequently)
      overridesTraits = true
    }

    // Live region mode.
    let resolvedLive: A11yLiveMode
    switch Self.asciiLowerTrimmed(live) {
    case "assertive": resolvedLive = .assertive
    case "polite": resolvedLive = .polite
    case "off": resolvedLive = .off
    default: resolvedLive = implicitLive
    }

    // Label override (nil leaves platform dynamic label untouched).
    let resolvedLabel = label

    // Value override (nil leaves platform dynamic value untouched, e.g. UITextField/UITextView text).
    let resolvedValue: String?
    if let vt = valueText {
      resolvedValue = vt
    } else {
      var parts: [String] = []
      if let nowStr = Self.asciiLowerTrimmed(valueNow), let now = Double(nowStr), now.isFinite {
        if let minStr = Self.asciiLowerTrimmed(valueMin), let minV = Double(minStr), minV.isFinite,
           let maxStr = Self.asciiLowerTrimmed(valueMax), let maxV = Double(maxStr), maxV.isFinite,
           maxV > minV {
          let pct = Int(((now - minV) / (maxV - minV) * 100.0).rounded())
          parts.append("\(pct)%")
        } else {
          parts.append(Self.formatNumber(now))
        }
      }
      if let checkedLower = Self.asciiLowerTrimmed(checked) {
        if roleLower == "switch" {
          switch checkedLower {
          case "true": parts.append("1")
          case "false": parts.append("0")
          case "mixed": parts.append("mixed")
          default: break
          }
        } else {
          switch checkedLower {
          case "true": parts.append("checked")
          case "false": parts.append("unchecked")
          case "mixed": parts.append("mixed")
          default: break
          }
        }
      }
      if pressedLower == "mixed" {
        parts.append("mixed")
      }
      if let expandedLower = Self.asciiLowerTrimmed(expanded) {
        switch expandedLower {
        case "true": parts.append("expanded")
        case "false": parts.append("collapsed")
        default: break
        }
      }
      if isBusy {
        parts.append("busy")
      }
      resolvedValue = parts.isEmpty ? nil : parts.joined(separator: ", ")
    }

    // Hint override (nil leaves platform hint untouched).
    var hintParts: [String] = []
    if let rd = roleDescription, !rd.isEmpty {
      hintParts.append(rd)
    }
    if let desc = description, !desc.isEmpty {
      hintParts.append(desc)
    } else {
      if kind != .input, let ph = placeholder, !ph.isEmpty {
        hintParts.append(ph)
      }
      if let inv = Self.asciiLowerTrimmed(invalid), inv != "false" {
        hintParts.append("invalid")
      }
      if Self.asciiLowerTrimmed(required) == "true" {
        hintParts.append("required")
      }
      if readOnly || Self.asciiLowerTrimmed(ariaReadOnly) == "true" {
        hintParts.append("read-only")
      }
    }
    let resolvedHint = hintParts.isEmpty ? nil : hintParts.joined(separator: ", ")

    // Modal.
    let modalLower = Self.asciiLowerTrimmed(modal)
    let viewIsModal: Bool
    let overridesViewIsModal: Bool
    if modalLower == "true" {
      viewIsModal = true
      overridesViewIsModal = true
    } else if modalLower == "false" {
      viewIsModal = false
      overridesViewIsModal = true
    } else {
      viewIsModal = defaults.viewIsModal
      overridesViewIsModal = false
    }

    return ResolvedAccessibility(
      isElement: isElement,
      elementsHidden: false,
      viewIsModal: viewIsModal,
      containerType: containerType,
      traits: traits,
      label: resolvedLabel,
      hint: resolvedHint,
      value: resolvedValue,
      live: resolvedLive,
      blockInteraction: false,
      overridesIsElement: overridesIsElement,
      overridesTraits: overridesTraits,
      overridesContainerType: overridesContainerType,
      overridesViewIsModal: overridesViewIsModal
    )
  }
}
