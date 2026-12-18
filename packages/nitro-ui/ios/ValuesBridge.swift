internal import UIKit

// The values JS reads (docs/JS-VALUES.md): the engine computes them; a role, which only UIKit
// knows, is resolved here when JS asks, under the window's appearance.

@_silgen_name("nuc_set_color_resolver")
private func nuc_set_color_resolver(
  _ resolve: @convention(c) (UnsafePointer<UInt8>?, Int, Bool) -> UInt32)

@_silgen_name("nuc_values_changed")
private func nuc_values_changed()

@_silgen_name("nuc_set_contrast")
private func nuc_set_contrast(_ contrast: UInt8)

enum ValuesBridge {
  private static var registered = false
  /// The view whose traits a role resolves with: the window probe of the last window that changed.
  private weak static var probe: UIView?

  /// Registers the color resolver once; called when the package's native objects are created.
  static func register() {
    if registered { return }
    registered = true
    nuc_set_color_resolver { bytes, length, dark in
      guard let bytes else { return 0 }
      return ValuesBridge.resolve(UnsafeRawBufferPointer(start: bytes, count: length), dark: dark)
    }
  }

  /// The window's appearance changed (or a window appeared): `prefers-contrast` and the roles JS
  /// read may differ now.
  static func windowChanged(_ view: UIView) {
    probe = view
    nuc_set_contrast(view.traitCollection.accessibilityContrast == .high ? 1 : 0)
    nuc_values_changed()
  }

  /// A color value of the engine's wire (a role, an expression of one, a color per appearance)
  /// resolved under the window's traits with the scheme `dark`, as `0xRRGGBBAA` sRGB (clipped:
  /// NitroUI's colors are sRGB). 0 (transparent) for a value that isn't a color.
  static func resolve(_ bytes: UnsafeRawBufferPointer, dark: Bool) -> UInt32 {
    var cursor = CssPaint.ByteCursor(bytes)
    guard let value = try? CssPaint.StyleValueReader.styleValue(&cursor),
          let color = CssPaint.ColorRoles.color(value) else { return 0 }
    let base = probe?.traitCollection ?? UITraitCollection.current
    let traits = UITraitCollection(traitsFrom: [base, UITraitCollection(userInterfaceStyle: dark ? .dark : .light)])
    // `.tintColor` is the window's tint: resolved through the probe, which inherits it.
    let resolved = (isTint(value) ? (probe?.tintColor ?? color) : color).resolvedColor(with: traits)
    return rgba(resolved)
  }

  private static func isTint(_ value: CssPaint.StyleValue) -> Bool {
    if case .colorRole(let code) = value { return code == 6 }
    return false
  }

  /// A UIKit color as sRGB 8-bit, channels clipped to 0–1 (a wide-gamut system color leaves it in
  /// extended sRGB).
  static func rgba(_ c: UIColor) -> UInt32 {
    guard let (_, ch) = CssPaint.ColorExpressions.components(c) else { return 0 }
    let b = { (v: Double?) -> UInt32 in UInt32((min(max(v ?? 0, 0), 1) * 255).rounded()) }
    return b(ch.c[0]) << 24 | b(ch.c[1]) << 16 | b(ch.c[2]) << 8 | b(ch.alpha ?? 1)
  }
}
