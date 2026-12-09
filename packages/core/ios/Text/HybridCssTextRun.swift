internal import NitroModules
internal import NitroUIRenderer
internal import UIKit

/// The native side of `CssTextRun` (src/CssTextRun.nitro.ts): a nested text. A host instance like any view, so that
/// React nests texts through any component, with a layout node of its own (an element for the cascade) and nothing
/// on screen: `view` is a placeholder NitroUI's view protocol asks for, never in a window. Its text
/// (`HybridCssRichText`) draws its characters.
final class HybridCssTextRun: HybridCssTextRunSpec, TextContentHolder {
  typealias AllowedChildrenType = HybridCssTextRun

  let view = UIView()
  let layoutNode = LayoutNode()
  var parentReference: (any HybridViewSpec)?
  var gestureRecognizers: [any HybridGestureRecognizerSpec] = []

  override init() throws {
    try super.init()
    nuc_node_set_element(layoutNode.ref, 7)
  }

  var runs: [WeakRun] = []
  var content: [String] = [] {
    didSet { if content != oldValue { contentChanged() } }
  }
  var slot: Double = 0 {
    didSet { if slot != oldValue { contentChanged() } }
  }
  /// `slot` as an index.
  var position: Int { slot.isFinite && slot >= 0 ? Int(slot) : 0 }

  func contentChanged() {
    (parentReference as? any TextContentHolder)?.contentChanged()
  }

  func appendChild(child: any HybridViewSpec) throws {
    try adopt(child, before: nil, parent: self)
  }

  func insertBefore(child: any HybridViewSpec, beforeChild: any HybridViewSpec) throws {
    if child === beforeChild { return }
    try adopt(child, before: beforeChild, parent: self)
  }

  func removeChild(child: any HybridViewSpec) throws {
    release(child)
  }

  /// A run has no box: the layout gives it no frame.
  func setFrame(frame: Frame) throws {}
}
