internal import NitroLayout
internal import NitroUIRenderer
internal import UIKit
internal import UIKit.UIGestureRecognizerSubclass

/// The engine's `nuc_text_touch` (nucss_engine.h): a touch on a text with runs, by the character under it.
@_silgen_name("nuc_text_touch")
private func nuc_text_touch(_ text: OpaquePointer?, _ offset: Int32, _ phase: UInt8) -> Bool

/// Presses on a text and its runs (nested texts with `onPress`), and `:active` on a run: which character of a label
/// a touch is on, and the touch told to the engine, which knows the runs.
///
/// Two recognizers on the label, added when the engine says the text takes touches (`TextRuns.takesTouches`):
/// - an observer that takes no touch (as `PressObserver` of a view's `:active`): it tells the engine where the touch
///   goes down, moves and ends. The engine keeps `:active` and calls the press handler when the touch ends on the
///   element it went down on;
/// - a tap recognizer that begins only when the touch went down on something that can be pressed. It does nothing
///   itself: by recognizing it makes the tap this text's, so a tap recognizer of a view around the text doesn't
///   fire for a pressed link, and one on the text itself waits for it to fail. A tap anywhere else is theirs.
enum TextHit {
  /// Adds the recognizers to a label whose text takes touches, or takes them away.
  @MainActor
  static func sync(_ label: UILabel, node: OpaquePointer?, takesTouches: Bool) {
    let observer = label.gestureRecognizers?.first { $0 is RunTouchObserver } as? RunTouchObserver
    if !takesTouches {
      if let observer {
        label.removeGestureRecognizer(observer.tap)
        label.removeGestureRecognizer(observer)
      }
      return
    }
    // A UILabel takes touches only when told to.
    if !label.isUserInteractionEnabled { label.isUserInteractionEnabled = true }
    guard observer == nil else { return }
    let added = RunTouchObserver(node: node)
    label.addGestureRecognizer(added)
    label.addGestureRecognizer(added.tap)
  }

  /// The character of the label's shown string that is drawn at `point` (the label's coordinates); `nil` where no
  /// glyph is. The label's attributed text laid out by TextKit as the label draws it: in its content box, centered
  /// vertically, wrapped, cut at its line limit. TextKit's lines can differ from the label's own by a character at
  /// a line's end.
  @MainActor
  static func character(of label: UILabel, at point: CGPoint, insets: UIEdgeInsets) -> Int? {
    guard let attributed = label.attributedText, attributed.length > 0 else { return nil }
    let box = label.bounds.inset(by: insets)
    let storage = NSTextStorage(attributedString: attributed)
    // A truncating line break mode in a paragraph style makes TextKit lay the paragraph out as one line; the label
    // wraps and truncates its last line. The container does that here.
    storage.enumerateAttribute(.paragraphStyle, in: NSRange(location: 0, length: storage.length)) { value, range, _ in
      guard let style = (value as? NSParagraphStyle)?.mutableCopy() as? NSMutableParagraphStyle,
        style.lineBreakMode != .byWordWrapping, style.lineBreakMode != .byCharWrapping
      else { return }
      style.lineBreakMode = .byWordWrapping
      storage.addAttribute(.paragraphStyle, value: style, range: range)
    }
    let container = NSTextContainer(size: CGSize(width: box.width, height: .greatestFiniteMagnitude))
    container.lineFragmentPadding = 0
    container.maximumNumberOfLines = label.numberOfLines
    container.lineBreakMode = label.lineBreakMode
    let manager = NSLayoutManager()
    manager.addTextContainer(container)
    storage.addLayoutManager(manager)
    manager.ensureLayout(for: container)
    let used = manager.usedRect(for: container)
    let top = box.minY + max(0, (box.height - used.height) / 2)
    let at = CGPoint(x: point.x - box.minX, y: point.y - top)
    let glyph = manager.glyphIndex(for: at, in: container)
    guard glyph < manager.numberOfGlyphs,
      manager.boundingRect(forGlyphRange: NSRange(location: glyph, length: 1), in: container).contains(at)
    else {
      return nil
    }
    return manager.characterIndexForGlyph(at: glyph)
  }
}

/// Tells the engine of a touch on a text with runs. It takes no touch and never recognizes.
final class RunTouchObserver: UIGestureRecognizer, UIGestureRecognizerDelegate {
  private let node: OpaquePointer?
  /// How far a touch may leave the label and still be on it: UIKit's controls use about 70 pt.
  private let slop: CGFloat = 70
  /// The touch went down on something that can be pressed.
  fileprivate(set) var targeted = false
  let tap = RunTap()

  init(node: OpaquePointer?) {
    self.node = node
    super.init(target: nil, action: nil)
    cancelsTouchesInView = false
    delaysTouchesBegan = false
    delaysTouchesEnded = false
    delegate = self
    tap.observer = self
  }

  /// The character under a touch as the engine counts it: of the text's source string. -1 on no character.
  private func offset(_ touch: UITouch) -> Int32 {
    guard let label = view as? UILabel else { return -1 }
    let insets = NLGetInsets(node)
    let edges = UIEdgeInsets(
      top: CGFloat(insets.top), left: CGFloat(insets.left), bottom: CGFloat(insets.bottom), right: CGFloat(insets.right))
    guard let shown = TextHit.character(of: label, at: touch.location(in: label), insets: edges) else { return -1 }
    return Int32(CssPaint.sourceOffset(label, shown: shown))
  }

  override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
    guard let touch = touches.first else { return }
    targeted = nuc_text_touch(node, offset(touch), 0)
  }

  override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) {
    guard let view, let touch = touches.first else { return }
    if view.bounds.insetBy(dx: -slop, dy: -slop).contains(touch.location(in: view)) {
      _ = nuc_text_touch(node, offset(touch), 1)
    } else {
      _ = nuc_text_touch(node, -1, 3)
    }
  }

  override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
    _ = nuc_text_touch(node, touches.first.map(offset) ?? -1, 2)
    state = .failed
  }

  override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) {
    _ = nuc_text_touch(node, -1, 3)
    state = .failed
  }

  override func reset() {
    super.reset()
    targeted = false
  }

  /// A scroll that starts ends the press, as it un-highlights a button.
  override func canBePrevented(by preventingGestureRecognizer: UIGestureRecognizer) -> Bool {
    isScroll(preventingGestureRecognizer)
  }

  func gestureRecognizer(
    _ gestureRecognizer: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer
  ) -> Bool {
    !isScroll(other)
  }

  private func isScroll(_ recognizer: UIGestureRecognizer) -> Bool {
    recognizer is UIPanGestureRecognizer && recognizer.view is UIScrollView
  }
}

/// Makes a tap on something a text can press the text's own: it recognizes when the touch went down on a pressable
/// element, and so keeps the tap recognizers around the text from firing for it. The press itself is the engine's.
final class RunTap: UITapGestureRecognizer, UIGestureRecognizerDelegate {
  fileprivate weak var observer: RunTouchObserver?

  init() {
    super.init(target: nil, action: nil)
    cancelsTouchesInView = false
    delegate = self
  }

  func gestureRecognizerShouldBegin(_ gestureRecognizer: UIGestureRecognizer) -> Bool {
    observer?.targeted ?? false
  }

  /// A tap recognizer on the same text (the author's `gestureRecognizers`) waits for this one to fail: off a
  /// pressable element it fails at once.
  func gestureRecognizer(
    _ gestureRecognizer: UIGestureRecognizer, shouldBeRequiredToFailBy other: UIGestureRecognizer
  ) -> Bool {
    other is UITapGestureRecognizer && other.view === view
  }

  func gestureRecognizer(
    _ gestureRecognizer: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer
  ) -> Bool {
    other is RunTouchObserver
  }
}
