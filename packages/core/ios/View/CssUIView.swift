internal import UIKit

/// The `UIView` of nucss's `View` (`HybridCssView`). Plain: its subviews, background, border and corners are
/// its own layer's, with no content view in between, and its box (background, border, corners, shadows) is drawn by
/// nucss's painter only. What it adds to `UIView`:
///
/// - hit-testing by `cssHitMode` ([CssHitTarget]);
/// - a call when its size changes (`resized`), for the inline values that follow it.
final class CssUIView: UIView, CssHitTarget {
  /// Objective-C visible for nuc-bench's probe, which sets it in tests without linking this module.
  @objc var cssHitMode: UInt8 = 0

  /// Called after a layout that changed the view's size.
  var resized: ((CssUIView) -> Void)?
  private var laidOutSize: CGSize = .zero

  override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
    if cssHitMode == 0 { return super.hitTest(point, with: event) }
    if cssHitMode & CssHit.notSubtree != 0 { return nil }
    let hit = super.hitTest(point, with: event)
    return hit === self ? nil : hit
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    guard bounds.size != laidOutSize else { return }
    laidOutSize = bounds.size
    resized?(self)
  }
}
