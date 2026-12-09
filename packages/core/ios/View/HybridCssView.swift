internal import NitroModules
internal import NitroUIRenderer
internal import UIKit

/// The native side of `CssView` (src/CssView.nitro.ts), nucss's `View`. Built as NitroUI's own views are
/// (its glass views): the layout node and the view are ours; frames, children, gestures, animations, opacity and
/// transforms come from NitroUI's `View` protocol extensions.
///
/// The view's box — what NitroUI's container draws: background color or linear gradient, border width and color,
/// corner radius, masked corners and curve, box shadows, the overflow clip — is drawn by nucss's painter as
/// the view's inline style (`CssPaint.setInline`), so it combines with the view's CSS as an inline style does on the
/// web: where both set a property, the inline value wins. NitroUI's own rules for these props are kept: the corner
/// radius is clamped to half the shorter side, only the masked corners are rounded, a gradient replaces the
/// background color, `setBackgroundColor` replaces or removes the gradient.
final class HybridCssView: HybridCssViewSpec {
  typealias AllowedChildrenType = any View

  let view = CssUIView()
  let layoutNode = LayoutNode()
  var parentReference: (any HybridViewSpec)?
  var gestureRecognizers: [any HybridGestureRecognizerSpec] = []

  private var backgroundRGBA: Double?
  private var gradient: CssLinearGradient?
  private var borderRGBA: Double?
  private var border: Double?
  private var radius: Double = 0
  private var corners: [Corner] = [.topleft, .topright, .bottomleft, .bottomright]
  private var curve: CornerCurve = .circular
  private var clips = false

  override init() throws {
    try super.init()
    nuc_node_set_element(layoutNode.ref, 1)
    let states = nuc_node_states(layoutNode.ref)
    if (states & (1 | 16)) != 0 {
      HybridStateTracker.attachObservers(to: view, node: layoutNode.ref)
    }
  }

  private func syncResizedHook() {
    if radius > 0 || gradient != nil {
      if view.resized == nil {
        view.resized = { [weak self] _ in
          guard let self else { return }
          // What depends on the size: the clamped radius and the gradient's line.
          var changes = radiusChanges()
          if gradient != nil { changes.append((CssPaint.SID.backgroundImage, gradientValue())) }
          CssPaint.setInline(changes, on: view)
        }
      }
    } else {
      view.resized = nil
    }
  }

  // MARK: Background

  var backgroundColor: Double? { gradient == nil ? backgroundRGBA : nil }

  func setBackgroundColor(color: Double?) throws {
    if let color { _ = try Self.rgba(color) }
    backgroundRGBA = color
    gradient = nil
    syncResizedHook()
    CssPaint.setInline([
      (CssPaint.SID.backgroundColor, try color.map(Self.rgba)),
      (CssPaint.SID.backgroundImage, nil),
    ], on: view)
  }

  func setBackgroundGradient(gradient: CssLinearGradient) throws {
    guard gradient.colors.count >= 2 else { throw RuntimeError("Linear gradients require at least two colors.") }
    _ = try gradient.colors.map(Self.rgba)
    if let locations = gradient.locations {
      guard locations.count == gradient.colors.count else {
        throw RuntimeError("Gradient locations must match the number of colors.")
      }
      var previous = 0.0
      for location in locations {
        guard location.isFinite && location >= previous && location <= 1 else {
          throw RuntimeError("Gradient locations must be ascending values between zero and one.")
        }
        previous = location
      }
    }
    for p in [gradient.start, gradient.end].compactMap({ $0 }) where !(p.x.isFinite && p.y.isFinite) {
      throw RuntimeError("Gradient start and end coordinates must be finite.")
    }
    self.gradient = gradient
    syncResizedHook()
    CssPaint.setInline([
      (CssPaint.SID.backgroundColor, nil),
      (CssPaint.SID.backgroundImage, gradientValue()),
    ], on: view)
  }

  /// The gradient as a CSS background layer over the border box: NitroUI's points are fractions of the view's size,
  /// the stops evenly spaced unless given; colors interpolated in sRGB, as `CAGradientLayer` does.
  private func gradientValue() -> CssPaint.StyleValue? {
    guard let g = gradient else { return nil }
    let w = Float(view.bounds.width), h = Float(view.bounds.height)
    let start = g.start ?? CssGradientPoint(x: 0.5, y: 0)
    let end = g.end ?? CssGradientPoint(x: 0.5, y: 1)
    let count = g.colors.count
    let stops = g.colors.enumerated().map { i, color in
      CssPaint.GradientStop(
        position: Float(g.locations?[i] ?? Double(i) / Double(count - 1)),
        color: (try? Self.rgba(color)) ?? .null)
    }
    let layer = CssPaint.Layer(
      image: .linear(x1: Float(start.x) * w, y1: Float(start.y) * h, x2: Float(end.x) * w, y2: Float(end.y) * h),
      tile: CssPaint.Frame(x: 0, y: 0, width: w, height: h),
      space: CssPaint.ColorSpaceCode.srgb.rawValue,
      stops: stops)
    return .layers([layer])
  }

  // MARK: Border

  var borderWidth: Double? {
    get { border }
    set {
      border = newValue
      CssPaint.setInline(borderChanges(), on: view)
    }
  }

  var borderColor: Double? { borderRGBA }

  func setBorderColor(color: Double?) throws {
    if let color { _ = try Self.rgba(color) }
    borderRGBA = color
    CssPaint.setInline(borderChanges(), on: view)
  }

  /// The four widths and colors, NitroUI's border: a width without a color of its own is black, a `CALayer`'s
  /// default (NitroUI's container); a color without a width draws nothing.
  private func borderChanges() -> [(UInt16, CssPaint.StyleValue?)] {
    let width = border ?? 0
    let w: CssPaint.StyleValue? = width > 0 ? .number(Float(width)) : nil
    let black: CssPaint.StyleValue = .rgba(r: 0, g: 0, b: 0, a: 255)
    let c: CssPaint.StyleValue? = borderRGBA.flatMap { try? Self.rgba($0) } ?? (width > 0 ? black : nil)
    return CssPaint.SID.borderWidth.map { ($0, w) } + CssPaint.SID.borderColor.map { ($0, c) }
  }

  // MARK: Corners

  var cornerRadius: Double {
    get { radius }
    set {
      radius = newValue
      syncResizedHook()
      CssPaint.setInline(radiusChanges(), on: view)
    }
  }

  var maskedCorners: [Corner] {
    get { corners }
    set {
      corners = newValue
      CssPaint.setInline(radiusChanges(), on: view)
    }
  }

  var cornerCurve: CornerCurve {
    get { curve }
    set {
      curve = newValue
      CssPaint.setInline([(CssPaint.SID.cornerShape, newValue == .continuous ? .keyword(1) : nil)], on: view)
    }
  }

  /// The four radii (`border-top-left-radius` … `border-bottom-left-radius`): NitroUI's radius clamped to half the
  /// shorter side, on the masked corners; nothing inline when there is no radius.
  private func radiusChanges() -> [(UInt16, CssPaint.StyleValue?)] {
    let used = min(radius, min(Double(view.bounds.width), Double(view.bounds.height)) / 2)
    let order: [Corner] = [.topleft, .topright, .bottomright, .bottomleft]
    return zip(CssPaint.SID.borderRadius, order).map { id, corner in
      guard radius > 0 else { return (id, nil) }
      return (id, .number(corners.contains(corner) ? Float(max(used, 0)) : 0))
    }
  }

  // MARK: Overflow

  var clipsToBounds: Bool {
    get { clips }
    set {
      clips = newValue
      let value: CssPaint.StyleValue? = newValue ? .keyword(CssPaint.CssOverflow.hidden.rawValue) : nil
      CssPaint.setInline([(CssPaint.SID.overflow, value), (CssPaint.SID.overflowY, value)], on: view)
    }
  }

  // MARK: Shadows

  func setBoxShadows(shadows: [CssBoxShadow]) throws {
    for s in shadows {
      guard s.offsetX.isFinite, s.offsetY.isFinite, s.blurRadius.isFinite, s.blurRadius >= 0,
        s.spreadDistance.isFinite
      else { throw RuntimeError("Box shadow offsets, blur and spread must be finite, and blur not negative.") }
    }
    let list = try shadows.map {
      CssPaint.Shadow(
        x: Float($0.offsetX), y: Float($0.offsetY), blur: Float($0.blurRadius), spread: Float($0.spreadDistance),
        inset: $0.inset, color: try Self.rgba($0.color))
    }
    CssPaint.setInline([(CssPaint.SID.boxShadow, list.isEmpty ? nil : .shadows(list))], on: view)
  }

  /// A NitroUI color, `0xRRGGBBAA`, as the painter's sRGB value.
  private static func rgba(_ color: Double) throws -> CssPaint.StyleValue {
    guard let v = UInt32(exactly: color) else {
      throw RuntimeError("Invalid color \(color): expected an integer between 0 and 0xffffffff in 0xRRGGBBAA format.")
    }
    return .rgba(r: UInt8(v >> 24), g: UInt8((v >> 16) & 0xff), b: UInt8((v >> 8) & 0xff), a: UInt8(v & 0xff))
  }
}
