internal import UIKit

/// The `UIView` of nucss's `View` (`HybridCssView`). Plain: its subviews, background, border and corners are
/// its own layer's, with no content view in between, and its box (background, border, corners, shadows) is drawn by
/// nucss's painter only. What it adds to `UIView`:
///
/// - hit-testing by `cssHitMode` ([CssHitTarget]);
/// - a call when its size changes (`resized`), for the inline values that follow it.
final class CssUIView: UIView, CssHitTarget, CssPaintView {
  /// Objective-C visible for nuc-bench's probe, which sets it in tests without linking this module.
  @objc var cssHitMode: UInt8 = 0

  /// When `true` (`inert`), this view and its subtree take no touches.
  var isInert: Bool = false

  /// Direct reference to this view's `ViewPaint`, avoiding associated-object lookups on the hot path.
  var viewPaint: CssPaint.ViewPaint?

  /// Called after a layout that changed the view's size.
  var resized: ((CssUIView) -> Void)?
  private var laidOutSize: CGSize = .zero

  override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
    if isInert { return nil }
    if cssHitMode == 0 { return super.hitTest(point, with: event) }
    if cssHitMode & CssHit.notSubtree != 0 { return nil }
    let hit = super.hitTest(point, with: event)
    return hit === self ? nil : hit
  }

  override var isAccessibilityElement: Bool {
    get {
      if let dynamic = Accessibility.dynamicIsElement(for: self) { return dynamic }
      return super.isAccessibilityElement
    }
    set {
      super.isAccessibilityElement = newValue
    }
  }

  override var accessibilityContainerType: UIAccessibilityContainerType {
    get {
      if let dynamic = Accessibility.dynamicContainerType(for: self) { return dynamic }
      return super.accessibilityContainerType
    }
    set {
      super.accessibilityContainerType = newValue
    }
  }

  override var accessibilityLabel: String? {
    get {
      if let explicit = super.accessibilityLabel { return explicit }
      if isAccessibilityElement { return Accessibility.aggregateLabel(of: self) }
      return nil
    }
    set {
      super.accessibilityLabel = newValue
    }
  }

  override func didAddSubview(_ subview: UIView) {
    super.didAddSubview(subview)
    Accessibility.notifySubviewAdded(subview, to: self)
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    guard bounds.size != laidOutSize else { return }
    laidOutSize = bounds.size
    resized?(self)
  }
}
