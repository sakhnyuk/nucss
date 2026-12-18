internal import NitroModules
internal import NitroUIRenderer
internal import UIKit
internal import UIKit.UIGestureRecognizerSubclass

/// The engine's `nuc_node_set_state` (nucss_engine.h), linked into the app by the layout
/// provider @nucss/nitro-ui/layout.
@_silgen_name("nuc_node_set_state")
private func nuc_node_set_state(_ node: OpaquePointer?, _ bit: UInt8, _ on: Bool)

/// The engine's `nuc_node_set_element` (nucss_engine.h).
@_silgen_name("nuc_node_set_element")
internal func nuc_node_set_element(_ node: OpaquePointer?, _ element: UInt16)

/// The engine's `nuc_node_states` (nucss_engine.h).
@_silgen_name("nuc_node_states")
internal func nuc_node_states(_ node: OpaquePointer?) -> UInt8

/// The engine's `nuc_set_window`.
@_silgen_name("nuc_set_window")
private func nuc_set_window(
  _ width: Float, _ height: Float, _ textScale: Float,
  _ top: Float, _ right: Float, _ bottom: Float, _ left: Float)

/// The engine's `nuc_set_state_tracker` (nucss_engine.h): attaches `:active` / `:hover` observers
/// to already-mounted views when a hot stylesheet update adds rules for them.
@_silgen_name("nuc_set_state_tracker")
private func nuc_set_state_tracker(
  _ track: @convention(c) (UnsafeMutableRawPointer?, OpaquePointer?, UInt8) -> Bool)

private let pressedBit: UInt8 = 1
private let focusedBit: UInt8 = 2
private let hoverBit: UInt8 = 16

/// A layout node from a view's `layoutNodePtr` (its address as the bits of a double).
private func node(of view: any HybridViewSpec) -> OpaquePointer? {
  let bits = view.layoutNodePtr.bitPattern
  return OpaquePointer(bitPattern: UInt(bits))
}

final class HybridStateTracker: HybridStateTrackerSpec {
  private static var trackerRegistered = false
  private var focusObservers: [FocusObserver] = []

  override init() throws {
    try super.init()
    PaintBridge.register()
    MotionBridge.register()
    ValuesBridge.register()
    if !Self.trackerRegistered {
      Self.trackerRegistered = true
      nuc_set_state_tracker { owner, target, _ in
        guard let host = PaintBridge.host(of: owner) else { return false }
        HybridStateTracker.attachObservers(to: host.view, node: target)
        return true
      }
    }
  }

  func trackMinContent(view: any HybridViewSpec) throws {
    guard let host = view as? any NitroUIRenderer.View, let label = host.view as? UILabel else { return }
    TextMinContent.track(label, node: node(of: view))
  }

  func initText(view: any HybridViewSpec) throws {
    let target = node(of: view)
    nuc_node_set_element(target, 2)
    guard let host = view as? any NitroUIRenderer.View, let label = host.view as? UILabel else { return }
    TextMinContent.track(label, node: target)
  }

  static func attachObservers(to uiView: UIView, node target: OpaquePointer?) {
    if uiView.gestureRecognizers?.contains(where: { $0 is PressObserver }) == true { return }
    uiView.addGestureRecognizer(PressObserver(node: target))
    uiView.addGestureRecognizer(HoverObserver(node: target))
  }

  func track(view: any HybridViewSpec) throws {
    guard let host = view as? any NitroUIRenderer.View else { return }
    Self.attachObservers(to: host.view, node: node(of: view))
  }

  func observeWindow(view: any HybridViewSpec) throws {
    guard let host = view as? any NitroUIRenderer.View else { return }
    WindowProbe.attach(near: host.view)
  }

  func setReadOnly(view: any HybridViewSpec, readOnly: Bool) throws {
    guard let host = view as? any NitroUIRenderer.View else { return }
    guard let field = Self.textInput(in: host.view) else { return }
    // An empty input view in place of the keyboard: the field still takes focus and selection.
    let none: UIView? = readOnly ? UIView(frame: .zero) : nil
    if let text = field as? UITextField {
      if (text.inputView != nil) == readOnly { return }
      text.inputView = none
    } else if let text = field as? UITextView {
      if (text.inputView != nil) == readOnly { return }
      text.inputView = none
    }
    if field.isFirstResponder { field.reloadInputViews() }
  }

  /// The text field or text view of a text input: the view itself or one inside it.
  private static func textInput(in view: UIView) -> UIView? {
    if view is UITextField || view is UITextView { return view }
    for sub in view.subviews {
      if let found = textInput(in: sub) { return found }
    }
    return nil
  }

  func trackFocus(view: any HybridViewSpec) throws {
    guard let host = view as? any NitroUIRenderer.View else { return }
    let uiView: UIView = host.view
    focusObservers.removeAll { $0.view == nil }
    if focusObservers.contains(where: { $0.view === uiView }) { return }
    focusObservers.append(FocusObserver(view: uiView, node: node(of: view)))
  }
}

/// Reports `:focus` while a text field or text view inside a view is editing (UIKit's editing
/// notifications; NitroUI's TextInput has no focus events).
private final class FocusObserver {
  weak var view: UIView?
  private let node: OpaquePointer?
  private var tokens: [NSObjectProtocol] = []

  init(view: UIView, node: OpaquePointer?) {
    self.view = view
    self.node = node
    let center = NotificationCenter.default
    let pairs: [(Notification.Name, Bool)] = [
      (UITextField.textDidBeginEditingNotification, true),
      (UITextField.textDidEndEditingNotification, false),
      (UITextView.textDidBeginEditingNotification, true),
      (UITextView.textDidEndEditingNotification, false),
    ]
    for (name, on) in pairs {
      tokens.append(center.addObserver(forName: name, object: nil, queue: nil) { [weak self] note in
        self?.changed(note, on: on)
      })
    }
  }

  private func changed(_ note: Notification, on: Bool) {
    guard let view, let editing = note.object as? UIView, editing.isDescendant(of: view) else { return }
    nuc_node_set_state(node, focusedBit, on)
  }

  deinit {
    tokens.forEach(NotificationCenter.default.removeObserver)
  }
}

/// An invisible view the size of the window that tells the engine the window's size, its safe
/// area and the user's text size, and again whenever they change (rotation, a split view, the
/// text size setting). One per window.
private final class WindowProbe: UIView {
  static func attach(near view: UIView) {
    // A view is often created before it is in a window: look again on the next turn.
    DispatchQueue.main.async {
      guard let window = view.window else { return }
      if window.subviews.contains(where: { $0 is WindowProbe }) { return }
      let probe = WindowProbe(frame: window.bounds)
      probe.autoresizingMask = [.flexibleWidth, .flexibleHeight]
      probe.isUserInteractionEnabled = false
      probe.alpha = 0
      window.insertSubview(probe, at: 0)
      probe.report()
    }
  }

  private var textSizeToken: NSObjectProtocol?

  override init(frame: CGRect) {
    super.init(frame: frame)
    textSizeToken = NotificationCenter.default.addObserver(
      forName: UIContentSizeCategory.didChangeNotification, object: nil, queue: nil
    ) { [weak self] _ in self?.report() }
  }

  required init?(coder: NSCoder) {
    fatalError("not from a storyboard")
  }

  deinit {
    if let textSizeToken { NotificationCenter.default.removeObserver(textSizeToken) }
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    report()
  }

  override func safeAreaInsetsDidChange() {
    super.safeAreaInsetsDidChange()
    report()
  }

  override func didMoveToWindow() {
    super.didMoveToWindow()
    if window != nil { ValuesBridge.windowChanged(self) }
  }

  // The appearance a role resolves in: the scheme, the contrast setting and the tint. The view's
  // own appearance is the window's (it overrides nothing).
  override func traitCollectionDidChange(_ previous: UITraitCollection?) {
    super.traitCollectionDidChange(previous)
    if traitCollection.userInterfaceStyle != previous?.userInterfaceStyle
      || traitCollection.accessibilityContrast != previous?.accessibilityContrast
      || traitCollection.userInterfaceLevel != previous?.userInterfaceLevel {
      ValuesBridge.windowChanged(self)
    }
  }

  override func tintColorDidChange() {
    super.tintColorDidChange()
    ValuesBridge.windowChanged(self)
  }

  func report() {
    guard let window else { return }
    let size = window.bounds.size
    let insets = window.safeAreaInsets
    // `rem` follows the body text size: 16 pt at the default setting (UIFontMetrics scales it).
    let textScale = UIFontMetrics.default.scaledValue(for: 16, compatibleWith: traitCollection) / 16
    nuc_set_window(
      Float(size.width), Float(size.height), Float(textScale),
      Float(insets.top), Float(insets.right), Float(insets.bottom), Float(insets.left))
  }
}

/// Watches the touches on a view (and on the views inside it, which UIKit also gives to the
/// recognizers of their ancestors) and reports `:active`. It never recognizes, cancels no touch
/// and runs beside every other recognizer, except a scroll view's pan: when scrolling starts it
/// fails and the press ends, as a UIButton's highlight does.
private final class PressObserver: UIGestureRecognizer, UIGestureRecognizerDelegate {
  private let node: OpaquePointer?
  /// How far a touch may leave the view and still press it: UIKit controls use about 70 pt.
  private let slop: CGFloat = 70

  private var pressed = false {
    didSet {
      if pressed != oldValue { nuc_node_set_state(node, pressedBit, pressed) }
    }
  }

  init(node: OpaquePointer?) {
    self.node = node
    super.init(target: nil, action: nil)
    cancelsTouchesInView = false
    delaysTouchesBegan = false
    delaysTouchesEnded = false
    delegate = self
  }

  override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
    pressed = true
  }

  override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) {
    guard let view, let touch = touches.first else { return }
    let point = touch.location(in: view)
    pressed = view.bounds.insetBy(dx: -slop, dy: -slop).contains(point)
  }

  override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
    pressed = false
    state = .failed
  }

  override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) {
    pressed = false
    state = .failed
  }

  override func reset() {
    super.reset()
    pressed = false
  }

  override func canBePrevented(by preventingGestureRecognizer: UIGestureRecognizer) -> Bool {
    return isScroll(preventingGestureRecognizer)
  }

  func gestureRecognizer(
    _ gestureRecognizer: UIGestureRecognizer,
    shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer
  ) -> Bool {
    return !isScroll(other)
  }

  private func isScroll(_ recognizer: UIGestureRecognizer) -> Bool {
    return recognizer.view is UIScrollView && recognizer is UIPanGestureRecognizer
  }
}

/// Reports `:hover` while a pointer (iPad trackpad or mouse, Mac) is over the view.
private final class HoverObserver: UIHoverGestureRecognizer {
  private let node: OpaquePointer?

  init(node: OpaquePointer?) {
    self.node = node
    super.init(target: nil, action: nil)
    addTarget(self, action: #selector(changed))
  }

  @objc private func changed() {
    switch state {
    case .began, .changed: nuc_node_set_state(node, hoverBit, true)
    default: nuc_node_set_state(node, hoverBit, false)
    }
  }
}
