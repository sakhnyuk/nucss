internal import UIKit

/// A view the painter can take out of hit-testing (`pointer-events`, `visibility`, `display: contents`): our own
/// view classes. `cssHitMode` holds the engine's `-nuc-hit` bits:
///
/// - 0: a target as UIKit decides;
/// - 1: not a target itself, its subviews are: a touch on its own area goes to whatever is behind it;
/// - 3: the whole subtree is no target.
///
/// Only the painter sets it. NitroUI's `isUserInteractionEnabled` is separate and wins: UIKit skips a view with it
/// off before asking the view.
protocol CssHitTarget: AnyObject {
  var cssHitMode: UInt8 { get set }
}

/// The bits of `cssHitMode`.
enum CssHit {
  /// The view itself is no target.
  static let notSelf: UInt8 = 1
  /// Its subviews are no targets either.
  static let notSubtree: UInt8 = 2
}
