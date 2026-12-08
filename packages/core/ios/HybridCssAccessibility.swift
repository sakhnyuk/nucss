internal import NitroModules
internal import NitroUIRenderer
internal import UIKit

/// Native iOS implementation of `CssAccessibility` (`CssAccessibility.nitro.ts`).
/// Keeps no references to any view; per-view state lives on the `UIView` itself.
final class HybridCssAccessibility: HybridCssAccessibilitySpec {
  override init() throws {
    try super.init()
  }

  func set(view: any HybridViewSpec, key: Double, value: String?) throws {
    guard let host = view as? any NitroUIRenderer.View else { return }
    let uiView: UIView = host.view
    MainActor.assumeIsolated { Accessibility.set(uiView, key: Int(key), value: value) }
  }

  func notifyTextChanged(view: any HybridViewSpec) throws {
    guard let host = view as? any NitroUIRenderer.View else { return }
    let uiView: UIView = host.view
    MainActor.assumeIsolated { Accessibility.notifyTextChanged(uiView) }
  }
}
