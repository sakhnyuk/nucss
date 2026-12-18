internal import ObjectiveC
internal import UIKit

/// Coordinates `isUserInteractionEnabled` among independent blockers (`cssHit`, `inert`, and
/// `disabled` on `TextInput`) for non-`CssHitTarget` views so interleaving them never restores
/// a stale value.
@MainActor
enum InteractionLock {
  struct Reason: OptionSet {
    let rawValue: UInt8
    static let cssHit   = Reason(rawValue: 1 << 0)
    static let inert    = Reason(rawValue: 1 << 1)
    static let disabled = Reason(rawValue: 1 << 2)
  }

  private static var stateKey: UInt8 = 0

  /// Tracks currently active live-region views weakly so `notifyTextChanged` and `notifySubviewAdded`
  /// exit in O(1) when no live region is mounted.
  private static let liveRegions = NSHashTable<UIView>.weakObjects()

  private final class State {
    var reasons: Reason = []
    var savedEnabled: Bool
    init(_ enabled: Bool) { self.savedEnabled = enabled }
  }

  static func set(_ view: UIView, reason: Reason, blocked: Bool) {
    let existing = objc_getAssociatedObject(view, &stateKey) as? State
    if !blocked {
      guard let s = existing, s.reasons.contains(reason) else { return }
      s.reasons.remove(reason)
      if s.reasons.isEmpty {
        view.isUserInteractionEnabled = s.savedEnabled
        objc_setAssociatedObject(view, &stateKey, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
      } else {
        view.isUserInteractionEnabled = false
      }
      return
    }
    let s: State
    if let existing {
      s = existing
    } else {
      s = State(view.isUserInteractionEnabled)
      objc_setAssociatedObject(view, &stateKey, s, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    }
    s.reasons.insert(reason)
    view.isUserInteractionEnabled = false
  }
}

/// UIKit accessibility bridge for all nucss components (`View`, `Text`, `ScrollView`, `Image`, `TextInput`).
/// State is stored per `UIView` as an associated object and removed when all attributes revert to empty
/// (ensuring clean recycling in NitroUI `List` cells).
@MainActor
enum Accessibility {
  private static var stateKey: UInt8 = 0

  /// Tracks currently active live-region views weakly so `notifyTextChanged` and `notifySubviewAdded`
  /// exit in O(1) when no live region is mounted.
  private static let liveRegions = NSHashTable<UIView>.weakObjects()

  /// Posted alongside `UIAccessibility.post(.announcement, ...)` so bench probes can verify live-region output
  /// on simulators without VoiceOver enabled.
  private static let announcementNotification = Notification.Name("nucss.a11y.announcement")

  /// Subset of `UIAccessibilityTraits` bits managed by `AccessibilitySpec`; all other (including private
  /// `UITextField`/`UITextView`) bits in `rawDefaultTraits` are preserved untouched.
  private static let managedTraitsMask: UIAccessibilityTraits = [
    .button, .link, .header, .image, .selected, .notEnabled,
    .adjustable, .updatesFrequently, .searchField, .summaryElement,
    .tabBar, .staticText,
  ]

  private final class WeakView {
    weak var view: UIView?
    init(_ view: UIView) { self.view = view }
  }

  @MainActor
  private final class State {
    var defaults: AccessibilityDefaults
    var rawDefaultTraits: UIAccessibilityTraits
    /// NitroUI's `MultilineTextInputView` (`UITextView`) stores `placeholder` in `accessibilityLabel`;
    /// snapshot only for `UITextView` so `UILabel` and `UITextField` keep their dynamic getters.
    var multilinePlaceholderLabel: String?
    var model = AccessibilityModel()
    var isDynamicLabelContainer = false
    var hasOverriddenIsElement = false
    var hasOverriddenElementsHidden = false
    var hasOverriddenViewIsModal = false
    var hasOverriddenContainerType = false
    var hasOverriddenTraits = false
    var hasOverriddenLabel = false
    var hasOverriddenHint = false
    var hasOverriddenValue = false
    var lastAppliedLabel: String?
    var inertApplied = false
    var inputDisabledApplied = false
    var lastAnnouncedText: String?
    var announcePending = false
    var pendingLabelChanged = false
    var pendingChangedSources: [WeakView] = []
    var effectiveLive: A11yLiveMode = .off
    var elementsHidden = false

    init(view: UIView) {
      let rawTraits = view.accessibilityTraits
      self.rawDefaultTraits = rawTraits
      self.multilinePlaceholderLabel = (view is UITextView) ? view.accessibilityLabel : nil
      self.defaults = AccessibilityDefaults(
        isElement: view.isAccessibilityElement,
        traits: Accessibility.toSpecTraits(rawTraits),
        elementsHidden: view.accessibilityElementsHidden,
        viewIsModal: view.accessibilityViewIsModal,
        containerType: Accessibility.toSpecContainerType(view.accessibilityContainerType)
      )
    }
  }

  private static func existing(_ view: UIView) -> State? {
    objc_getAssociatedObject(view, &stateKey) as? State
  }

  private static func state(for view: UIView) -> State {
    if let s = existing(view) { return s }
    let s = State(view: view)
    objc_setAssociatedObject(view, &stateKey, s, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return s
  }

  static func isCssHidden(_ view: UIView) -> Bool {
    existing(view)?.model.cssHidden ?? false
  }

  /// Lazily resolves `isAccessibilityElement` for `<View aria-label>` without `role`: NitroUI applies
  /// props in `createInstance` before children are appended, so evaluating subviews lazily ensures a
  /// labeled container with accessible children stays a `.semanticGroup` rather than hiding its children.
  static func dynamicIsElement(for view: CssUIView) -> Bool? {
    guard let s = existing(view), s.isDynamicLabelContainer else { return nil }
    return !hasAccessibleSubview(in: view)
  }

  /// Lazily resolves `accessibilityContainerType` for `<View aria-label>` without `role`.
  static func dynamicContainerType(for view: CssUIView) -> UIAccessibilityContainerType? {
    guard let s = existing(view), s.isDynamicLabelContainer else { return nil }
    return hasAccessibleSubview(in: view) ? .semanticGroup : toUIKitContainerType(s.defaults.containerType)
  }

  static func set(_ view: UIView, key rawKey: Int, value: String?) {
    guard let key = A11yKey(rawValue: rawKey) else { return }
    if value == nil && existing(view) == nil { return }
    let s = state(for: view)
    let prevLabel = s.model.label
    syncExternalLabelIfChanged(view, state: s)
    s.model.set(key, value: value)
    apply(view, state: s, labelChanged: key == .label && s.model.label != prevLabel)
  }

  static func setCssHidden(_ view: UIView, _ hidden: Bool) {
    if !hidden && existing(view) == nil { return }
    let s = state(for: view)
    if s.model.cssHidden == hidden { return }
    syncExternalLabelIfChanged(view, state: s)
    s.model.cssHidden = hidden
    apply(view, state: s, labelChanged: false)
  }

  /// Walks `view` and its ancestors to find the nearest active live region (`polite` / `assertive`)
  /// and coalesces an announcement of the updated text (or the aggregated container when `aria-atomic="true"`).
  static func notifyTextChanged(_ view: UIView) {
    guard liveRegions.anyObject != nil else { return }
    var node: UIView? = view
    while let current = node {
      if let s = existing(current) {
        if s.effectiveLive != .off {
          if current.window == nil {
            s.lastAnnouncedText = liveText(for: current, state: s, changedSources: [WeakView(view)], labelChanged: false)
          } else {
            if !s.pendingChangedSources.contains(where: { $0.view === view }) {
              s.pendingChangedSources.append(WeakView(view))
            }
            scheduleAnnouncement(current, state: s)
          }
          return
        }
        // Explicit `aria-live="off"` or a hidden subtree (`aria-hidden` / `inert`) stops propagation;
        // `visibility: hidden` does not because a descendant with `visibility: visible` remains accessible.
        if s.model.live != nil || s.elementsHidden {
          return
        }
      }
      node = current.superview
    }
  }

  /// Notifies the nearest active live ancestor when a child is dynamically inserted into an already-mounted
  /// container (e.g. `{error && <Text>{error}</Text>}`).
  static func notifySubviewAdded(_ subview: UIView, to parent: UIView) {
    guard liveRegions.anyObject != nil, parent.window != nil else { return }
    var node: UIView? = parent
    while let current = node {
      if let s = existing(current) {
        if s.effectiveLive != .off {
          if !s.pendingChangedSources.contains(where: { $0.view === subview }) {
            s.pendingChangedSources.append(WeakView(subview))
          }
          scheduleAnnouncement(current, state: s)
          return
        }
        if s.model.live != nil || s.elementsHidden {
          return
        }
      }
      node = current.superview
    }
  }

  /// True for a `0×0` box (`display: none`), without excluding zero-height/width wrappers that hold
  /// positioned or overflowing accessible descendants.
  private static func isZeroBox(_ view: UIView) -> Bool {
    view.bounds.width == 0 && view.bounds.height == 0
  }

  /// Aggregates visible, accessible child text for composite widgets (`<View role="button"><Text>Save</Text></View>`).
  static func aggregateLabel(of view: UIView) -> String? {
    var parts: [String] = []
    collectLabels(in: view, into: &parts)
    return parts.isEmpty ? nil : parts.joined(separator: ", ")
  }

  private static func collectLabels(in parent: UIView, into parts: inout [String]) {
    for sub in parent.subviews {
      if sub.isHidden || sub.accessibilityElementsHidden || sub.alpha <= 0.01 || isZeroBox(sub) { continue }
      if !isCssHidden(sub) && sub.isAccessibilityElement {
        let text = sub.accessibilityLabel ?? (sub as? UILabel)?.text
        if let text, !text.isEmpty {
          parts.append(text)
        }
        continue
      }
      collectLabels(in: sub, into: &parts)
    }
  }

  private static func hasAccessibleSubview(in parent: UIView) -> Bool {
    for sub in parent.subviews {
      if sub.isHidden || sub.accessibilityElementsHidden || sub.alpha <= 0.01 || isZeroBox(sub) { continue }
      if !isCssHidden(sub) && sub.isAccessibilityElement { return true }
      if hasAccessibleSubview(in: sub) { return true }
    }
    return false
  }

  /// NitroUI's `MultilineTextInputView` (`UITextView`) overwrites `accessibilityLabel` when `placeholder` changes:
  /// detect external writes so restoring defaults returns the current `placeholder`.
  private static func syncExternalLabelIfChanged(_ view: UIView, state s: State) {
    guard view is UITextView else { return }
    if s.hasOverriddenLabel {
      if view.accessibilityLabel != s.lastAppliedLabel {
        s.multilinePlaceholderLabel = view.accessibilityLabel
      }
    } else {
      s.multilinePlaceholderLabel = view.accessibilityLabel
    }
  }

  private static func viewKind(of view: UIView) -> A11yViewKind {
    if view is UILabel { return .text }
    if view is UIImageView { return .image }
    if view is UITextField || view is UITextView { return .input }
    if view is UIScrollView { return .scroll }
    return .container
  }

  private static func resolve(_ view: UIView, state s: State) -> ResolvedAccessibility {
    let kind = viewKind(of: view)
    let hasChild = kind == .container && s.model.role == nil && s.model.label != nil
      ? hasAccessibleSubview(in: view)
      : false
    return s.model.resolve(kind: kind, defaults: s.defaults, hasAccessibleChild: hasChild)
  }

  private static func apply(_ view: UIView, state s: State, labelChanged: Bool) {
    if s.model.isEmpty {
      restore(view, state: s)
      objc_setAssociatedObject(view, &stateKey, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
      return
    }

    let resolved = resolve(view, state: s)
    s.effectiveLive = resolved.live
    s.elementsHidden = resolved.elementsHidden
    if resolved.live != .off {
      liveRegions.add(view)
    } else {
      liveRegions.remove(view)
    }
    s.isDynamicLabelContainer =
      (view is CssUIView) && s.model.role == nil && s.model.label != nil &&
      !resolved.elementsHidden && !s.model.cssHidden

    if resolved.overridesIsElement {
      view.isAccessibilityElement = resolved.isElement
      s.hasOverriddenIsElement = true
    } else if s.hasOverriddenIsElement {
      view.isAccessibilityElement = s.defaults.isElement
      s.hasOverriddenIsElement = false
    }

    if resolved.elementsHidden {
      view.accessibilityElementsHidden = true
      s.hasOverriddenElementsHidden = true
    } else if s.hasOverriddenElementsHidden {
      view.accessibilityElementsHidden = s.defaults.elementsHidden
      s.hasOverriddenElementsHidden = false
    }

    if resolved.overridesViewIsModal {
      view.accessibilityViewIsModal = resolved.viewIsModal
      s.hasOverriddenViewIsModal = true
    } else if s.hasOverriddenViewIsModal {
      view.accessibilityViewIsModal = s.defaults.viewIsModal
      s.hasOverriddenViewIsModal = false
    }

    if resolved.overridesContainerType {
      view.accessibilityContainerType = toUIKitContainerType(resolved.containerType)
      s.hasOverriddenContainerType = true
    } else if s.hasOverriddenContainerType {
      view.accessibilityContainerType = toUIKitContainerType(s.defaults.containerType)
      s.hasOverriddenContainerType = false
    }

    if resolved.overridesTraits {
      let mapped = toUIKitTraits(resolved.traits)
      view.accessibilityTraits = UIAccessibilityTraits(
        rawValue: (s.rawDefaultTraits.rawValue & ~Self.managedTraitsMask.rawValue) | mapped.rawValue
      )
      s.hasOverriddenTraits = true
    } else if s.hasOverriddenTraits {
      view.accessibilityTraits = s.rawDefaultTraits
      s.hasOverriddenTraits = false
    }

    if let hint = resolved.hint {
      view.accessibilityHint = hint
      s.hasOverriddenHint = true
    } else if s.hasOverriddenHint {
      view.accessibilityHint = nil
      s.hasOverriddenHint = false
    }

    if let value = resolved.value {
      view.accessibilityValue = value
      s.hasOverriddenValue = true
    } else if s.hasOverriddenValue {
      view.accessibilityValue = nil
      s.hasOverriddenValue = false
    }

    if let label = resolved.label {
      view.accessibilityLabel = label
      s.lastAppliedLabel = label
      s.hasOverriddenLabel = true
    } else if s.hasOverriddenLabel {
      view.accessibilityLabel = (view is UITextView) ? s.multilinePlaceholderLabel : nil
      s.lastAppliedLabel = nil
      s.hasOverriddenLabel = false
    }

    applyInert(view, state: s, inert: resolved.blockInteraction)
    applyInputDisabled(view, state: s, disabled: s.model.disabled)

    if resolved.live != .off {
      if view.window == nil {
        // Seed initial text on mount so mounting a live region does not spam VoiceOver.
        s.lastAnnouncedText = liveText(for: view, state: s, changedSources: [], labelChanged: false)
      } else if labelChanged {
        s.pendingLabelChanged = true
        scheduleAnnouncement(view, state: s)
      }
    } else {
      s.lastAnnouncedText = nil
      s.pendingLabelChanged = false
      s.pendingChangedSources.removeAll()
    }
  }

  private static func restore(_ view: UIView, state s: State) {
    s.isDynamicLabelContainer = false
    s.effectiveLive = .off
    s.elementsHidden = false
    liveRegions.remove(view)
    if s.hasOverriddenIsElement {
      view.isAccessibilityElement = s.defaults.isElement
      s.hasOverriddenIsElement = false
    }
    if s.hasOverriddenElementsHidden {
      view.accessibilityElementsHidden = s.defaults.elementsHidden
      s.hasOverriddenElementsHidden = false
    }
    if s.hasOverriddenViewIsModal {
      view.accessibilityViewIsModal = s.defaults.viewIsModal
      s.hasOverriddenViewIsModal = false
    }
    if s.hasOverriddenContainerType {
      view.accessibilityContainerType = toUIKitContainerType(s.defaults.containerType)
      s.hasOverriddenContainerType = false
    }
    if s.hasOverriddenTraits {
      view.accessibilityTraits = s.rawDefaultTraits
      s.hasOverriddenTraits = false
    }
    if s.hasOverriddenHint {
      view.accessibilityHint = nil
      s.hasOverriddenHint = false
    }
    if s.hasOverriddenValue {
      view.accessibilityValue = nil
      s.hasOverriddenValue = false
    }
    if s.hasOverriddenLabel {
      view.accessibilityLabel = (view is UITextView) ? s.multilinePlaceholderLabel : nil
      s.hasOverriddenLabel = false
      s.lastAppliedLabel = nil
    }
    applyInert(view, state: s, inert: false)
    applyInputDisabled(view, state: s, disabled: false)
  }

  private static func applyInert(_ view: UIView, state s: State, inert: Bool) {
    let becameInert = inert && !s.inertApplied
    if let cssView = view as? CssUIView {
      cssView.isInert = inert
    } else {
      InteractionLock.set(view, reason: .inert, blocked: inert)
    }
    s.inertApplied = inert
    if becameInert {
      view.endEditing(true)
    }
  }

  private static func applyInputDisabled(_ view: UIView, state s: State, disabled: Bool) {
    guard view is UITextField || view is UITextView else { return }
    let becameDisabled = disabled && !s.inputDisabledApplied
    InteractionLock.set(view, reason: .disabled, blocked: disabled)
    s.inputDisabledApplied = disabled
    if becameDisabled {
      view.endEditing(true)
    }
  }

  private static func liveText(
    for view: UIView,
    state s: State,
    changedSources: [WeakView],
    labelChanged: Bool
  ) -> String? {
    if labelChanged, let l = s.model.label, !l.isEmpty { return l }
    if let label = view as? UILabel {
      if let l = s.model.label, !l.isEmpty { return l }
      if let t = label.text, !t.isEmpty { return t }
      return nil
    }
    if s.model.atomic?.lowercased() == "true" {
      return aggregateLabel(of: view) ?? s.model.label
    }
    if !changedSources.isEmpty {
      var parts: [String] = []
      for ref in changedSources {
        guard let src = ref.view, src !== view else { continue }
        if src.isHidden || src.accessibilityElementsHidden || src.alpha <= 0.01 || isZeroBox(src) || isCssHidden(src) {
          continue
        }
        let text = existing(src)?.model.label ?? (src as? UILabel)?.text ?? src.accessibilityLabel ?? aggregateLabel(of: src)
        if let text, !text.isEmpty {
          parts.append(text)
        }
      }
      if !parts.isEmpty { return parts.joined(separator: ", ") }
    }
    if let agg = aggregateLabel(of: view), !agg.isEmpty { return agg }
    return s.model.label
  }

  private static func scheduleAnnouncement(_ view: UIView, state s: State) {
    guard view.window != nil else { return }
    if s.announcePending { return }
    s.announcePending = true
    DispatchQueue.main.async { [weak view] in
      guard let view, let current = existing(view) else { return }
      current.announcePending = false
      let sources = current.pendingChangedSources
      let labelWasChanged = current.pendingLabelChanged
      current.pendingChangedSources.removeAll()
      current.pendingLabelChanged = false
      guard view.window != nil else { return }
      let live = current.effectiveLive
      guard live != .off else { return }
      guard let text = liveText(for: view, state: current, changedSources: sources, labelChanged: labelWasChanged),
        !text.isEmpty else { return }
      guard text != current.lastAnnouncedText else { return }
      current.lastAnnouncedText = text
      let queued = live == .polite
      if #available(iOS 17.0, *) {
        let priority: UIAccessibilityPriority = live == .assertive ? .high : .default
        var attrs: [NSAttributedString.Key: Any] = [.accessibilitySpeechAnnouncementPriority: priority]
        if queued {
          attrs[.accessibilitySpeechQueueAnnouncement] = true
        }
        let attr = NSAttributedString(string: text, attributes: attrs)
        UIAccessibility.post(notification: .announcement, argument: attr)
      } else if queued {
        let attr = NSAttributedString(
          string: text,
          attributes: [.accessibilitySpeechQueueAnnouncement: true]
        )
        UIAccessibility.post(notification: .announcement, argument: attr)
      } else {
        UIAccessibility.post(notification: .announcement, argument: text)
      }
      NotificationCenter.default.post(
        name: announcementNotification,
        object: view,
        userInfo: [
          "text": text,
          "live": live == .assertive ? "assertive" : "polite",
          "queued": queued,
        ]
      )
    }
  }

  // MARK: Trait and container conversions

  private static func toUIKitTraits(_ t: A11yTraits) -> UIAccessibilityTraits {
    var out: UIAccessibilityTraits = []
    if t.contains(.button) { out.insert(.button) }
    if t.contains(.link) { out.insert(.link) }
    if t.contains(.header) { out.insert(.header) }
    if t.contains(.image) { out.insert(.image) }
    if t.contains(.selected) { out.insert(.selected) }
    if t.contains(.notEnabled) { out.insert(.notEnabled) }
    if t.contains(.adjustable) { out.insert(.adjustable) }
    if t.contains(.updatesFrequently) { out.insert(.updatesFrequently) }
    if t.contains(.searchField) { out.insert(.searchField) }
    if t.contains(.summaryElement) { out.insert(.summaryElement) }
    if t.contains(.tabBar) { out.insert(.tabBar) }
    if t.contains(.staticText) { out.insert(.staticText) }
    return out
  }

  private static func toSpecTraits(_ t: UIAccessibilityTraits) -> A11yTraits {
    var out: A11yTraits = []
    if t.contains(.button) { out.insert(.button) }
    if t.contains(.link) { out.insert(.link) }
    if t.contains(.header) { out.insert(.header) }
    if t.contains(.image) { out.insert(.image) }
    if t.contains(.selected) { out.insert(.selected) }
    if t.contains(.notEnabled) { out.insert(.notEnabled) }
    if t.contains(.adjustable) { out.insert(.adjustable) }
    if t.contains(.updatesFrequently) { out.insert(.updatesFrequently) }
    if t.contains(.searchField) { out.insert(.searchField) }
    if t.contains(.summaryElement) { out.insert(.summaryElement) }
    if t.contains(.tabBar) { out.insert(.tabBar) }
    if t.contains(.staticText) { out.insert(.staticText) }
    return out
  }

  private static func toUIKitContainerType(_ c: A11yContainerType) -> UIAccessibilityContainerType {
    switch c {
    case .none: return .none
    case .dataTable: return .dataTable
    case .list: return .list
    case .landmark: return .landmark
    case .semanticGroup: return .semanticGroup
    }
  }

  private static func toSpecContainerType(_ c: UIAccessibilityContainerType) -> A11yContainerType {
    switch c {
    case .none: return .none
    case .dataTable: return .dataTable
    case .list: return .list
    case .landmark: return .landmark
    case .semanticGroup: return .semanticGroup
    @unknown default: return .none
    }
  }
}
