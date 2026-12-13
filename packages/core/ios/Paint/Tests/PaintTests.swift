// The painting on UIKit views: `CssPaint.apply` on plain views and labels (a uniform box on the
// view's layer, a painted box, the view's own values back on `null`, text over the platform
// text), the transform matrices, gradient tiles and border pieces.
//
// Needs UIKit (an iOS simulator):
// compiled only with `-D CSS_PAINT_TESTS`.

#if CSS_PAINT_TESTS && canImport(UIKit)
import Testing
import UIKit
@testable import NitroCss

private typealias P = CssPaint
private typealias SID = CssPaint.SID

private let red = StyleValue.rgba(r: 255, g: 0, b: 0, a: 255)
private let blue = StyleValue.rgba(r: 0, g: 0, b: 255, a: 255)
private let gray = StyleValue.rgba(r: 128, g: 128, b: 128, a: 255)

/// Applies records to a view, as the engine sends them.
@MainActor @discardableResult
private func apply(_ view: UIView, _ records: [(UInt16, StyleValue)]) -> Bool {
    var b = Bytes()
    for (id, v) in records { b.record(id, v) }
    return b.b.withUnsafeBytes { P.apply(records: $0, to: view) }
}

private func sides(_ range: ClosedRange<UInt16>, _ values: [StyleValue]) -> [(UInt16, StyleValue)] {
    zip(range, values).map { ($0, $1) }
}

private func all(_ range: ClosedRange<UInt16>, _ value: StyleValue) -> [(UInt16, StyleValue)] {
    range.map { ($0, value) }
}

@MainActor private func box(_ w: CGFloat = 120, _ h: CGFloat = 60) -> UIView {
    UIView(frame: CGRect(x: 0, y: 0, width: w, height: h))
}

private func shapeLayers(_ view: UIView, _ name: String) -> [CAShapeLayer] {
    (view.layer.sublayers ?? []).filter { $0.name == name }.compactMap { $0 as? CAShapeLayer }
}

// MARK: - The box

@MainActor @Test func aViewNothingStylesIsNeverTouched() {
    let v = box()
    v.backgroundColor = .green
    #expect(P.ViewPaint.existing(v) == nil)
    P.resized(v)
    #expect(v.backgroundColor == .green && v.layer.sublayers == nil)
}

@MainActor @Test func aUniformBoxStaysOnItsLayer() {
    let v = box()
    apply(v, [(SID.backgroundColor, red)] + all(SID.borderWidth, .number(2)) + all(SID.borderColor, blue)
          + all(SID.borderRadius, .number(12)))
    #expect(v.layer.borderWidth == 2 && v.layer.cornerRadius == 12)
    #expect(v.backgroundColor == UIColor(red: 1, green: 0, blue: 0, alpha: 1))
    #expect(shapeLayers(v, "css.box.border").isEmpty, "one layer draws it")
}

@MainActor @Test func fourWidthsAndFourColorsArePainted() {
    let v = box()
    apply(v, sides(SID.borderWidth, [.number(1), .number(2), .number(3), .number(4)])
          + sides(SID.borderColor, [red, blue, gray, red]))
    #expect(v.layer.borderWidth == 0, "the painter draws it")
    // Solid sides by color: red (top, left), blue, gray.
    #expect(shapeLayers(v, "css.box.border").count == 3)
}

@MainActor @Test func nullPutsTheViewsOwnLayerBack() {
    let v = box()
    v.backgroundColor = .green
    v.layer.borderWidth = 1
    v.layer.cornerRadius = 4
    apply(v, [(SID.backgroundColor, red)] + sides(SID.borderWidth, [.number(1), .number(2), .number(3), .number(4)])
          + all(SID.borderRadius, .pair(20, 10)))
    #expect(v.layer.borderWidth == 0 && !shapeLayers(v, "css.box.border").isEmpty)
    apply(v, [(SID.backgroundColor, .null)] + all(SID.borderWidth, .null) + all(SID.borderRadius, .null))
    #expect(v.backgroundColor == .green && v.layer.borderWidth == 1 && v.layer.cornerRadius == 4)
    #expect(shapeLayers(v, "css.box.border").isEmpty && shapeLayers(v, "css.box.background").isEmpty)
    #expect(v.layer.mask == nil)
}

@MainActor @Test func onlyWhatTheCSSDeclaresChanges() {
    let v = box()
    v.backgroundColor = .green
    v.layer.cornerRadius = 6
    apply(v, all(SID.borderWidth, .number(2)) + all(SID.borderColor, blue))
    #expect(v.backgroundColor == .green, "no background of the author's: the view's own")
    #expect(v.layer.cornerRadius == 6, "no radius of the author's: the view's own")
}

@MainActor @Test func aPaintedBoxFollowsItsSize() throws {
    let v = box(100, 100)
    apply(v, sides(SID.borderWidth, [.number(4), .number(0), .number(0), .number(0)]) + [(SID.borderColor.lowerBound, red)])
    let top = try #require(shapeLayers(v, "css.box.border").first?.path)
    v.bounds.size = CGSize(width: 200, height: 100)
    P.resized(v)
    let wider = try #require(shapeLayers(v, "css.box.border").first?.path)
    #expect(wider.boundingBox.width > top.boundingBox.width)
}

@MainActor @Test func shadowsAreLayersUnderTheBox() throws {
    let v = box()
    apply(v, [(SID.boxShadow, .shadows([P.Shadow(x: 0, y: 2, blur: 8, spread: 0, inset: false, color: gray)]))])
    let outer = try #require(v.layer.sublayers?.first)
    #expect(outer.name == "css.box.shadows" && outer.sublayers?.first?.shadowRadius == 4)
    apply(v, [(SID.boxShadow, .null)])
    #expect(v.layer.sublayers?.contains { $0.name == "css.box.shadows" } != true)
}

/// `dashed`: each side a stroke of its centerline, dashes three widths long, the gaps fitted so a
/// dash is at both ends.
@MainActor @Test func dashedSidesAreStrokesWithFittedDashes() throws {
    let v = box()
    apply(v, all(SID.borderWidth, .number(3)) + all(SID.borderColor, gray)
          + all(SID.borderStyle, .keyword(P.CssLineStyle.dashed.rawValue)))
    let sides = shapeLayers(v, "css.box.border")
    #expect(sides.count == 4)
    let top = sides[0]
    #expect(top.fillColor == nil && top.lineWidth == 3 && top.lineCap == .butt)
    let dash = try #require(top.lineDashPattern?.map(\.doubleValue))
    #expect(dash[0] == 9)
    let length = P.BorderPieces.length(of: try #require(top.path))
    #expect(abs(length - 117) < 0.01)
}

@MainActor @Test func opacityAndTransformGiveTheViewsOwnBack() {
    let v = box()
    v.alpha = 0.8
    // UIView.alpha is backed by CALayer.opacity (Float), so capture the exact Float-rounded value UIKit stores.
    let originalAlpha = v.alpha
    apply(v, [(SID.opacity, .number(0.5)), (SID.rotate, .transform3([P.Transform3Function(.rotate, [0, 0, 1, 90])]))])
    #expect(v.alpha == 0.5 && !CATransform3DIsIdentity(v.layer.transform))
    apply(v, [(SID.opacity, .null), (SID.rotate, .null)])
    #expect(v.alpha == originalAlpha && abs(v.alpha - 0.8) < 1e-6 && CATransform3DIsIdentity(v.layer.transform))
}

// MARK: - Text

@MainActor private func label(_ text: String) -> UILabel {
    let l = UILabel(frame: CGRect(x: 0, y: 0, width: 200, height: 40))
    // As NitroUI's `HybridLabel.afterUpdate` sets it.
    let font = UIFont.systemFont(ofSize: 17)
    l.font = font
    l.textColor = .black
    l.attributedText = NSAttributedString(string: text, attributes: [.font: font, .foregroundColor: UIColor.black])
    return l
}

@MainActor @Test func textStylesAreLaidOverThePlatformText() throws {
    let l = label("Hello world")
    let measure = apply(l, [(SID.color, red), (SID.textTransform, .keyword(1)), (SID.fontWeight, .number(700))])
    #expect(measure, "a font change re-measures")
    let a = try #require(l.attributedText)
    #expect(a.string == "HELLO WORLD")
    let font = try #require(a.attribute(.font, at: 0, effectiveRange: nil) as? UIFont)
    #expect(font.pointSize == 17, "the size the CSS doesn't set is the label's own")
    #expect(P.FontResolver.weight(of: font) == .bold)
    #expect(!apply(l, [(SID.color, blue)]), "a color doesn't")
}

@MainActor @Test func nitroSettingTheTextAgainKeepsTheStyles() throws {
    let l = label("one")
    apply(l, [(SID.textTransform, .keyword(1))])
    // NitroUI sets a new text with its own attributes, then calls `reapplyText`.
    l.attributedText = NSAttributedString(string: "two", attributes: [.font: UIFont.systemFont(ofSize: 20)])
    P.reapplyText(l)
    #expect(l.attributedText?.string == "TWO")
    // Applied again without NitroUI changing it: the source stays "two", not "TWO".
    apply(l, [(SID.textTransform, .keyword(2))])
    #expect(l.attributedText?.string == "two")
    apply(l, [(SID.textTransform, .null)])
    #expect(l.attributedText?.string == "two")
    let font = try #require(l.attributedText?.attribute(.font, at: 0, effectiveRange: nil) as? UIFont)
    #expect(font.pointSize == 20, "NitroUI's text as it set it")
}

@MainActor @Test func lineClampAndItsNull() {
    let l = label("a b c")
    l.numberOfLines = 0
    apply(l, [(SID.lineClamp, .int(2))])
    #expect(l.numberOfLines == 2)
    apply(l, [(SID.lineClamp, .null)])
    #expect(l.numberOfLines == 0)
}

@MainActor @Test func aLabelsBackgroundStaysOnTheLabelAndRestoresToClear() {
    // BoxStyle.showBackground keeps a UILabel's background on the label itself (never nil, which fills black on
    // iOS 27, and never only on its layer, which UILabel overwrites on display).
    let l = label("x")
    apply(l, [(SID.backgroundColor, red)])
    #expect(l.backgroundColor == UIColor(red: 1, green: 0, blue: 0, alpha: 1))
    apply(l, [(SID.backgroundColor, .null)])
    #expect(l.backgroundColor == .clear)
}

// MARK: - Transforms

/// A CSS matrix as mathematics writes it (column vectors, `m[row][column]`).
private typealias Math4 = [[Double]]

/// The `CATransform3D` holds CSS's matrix transposed: Core Animation multiplies row vectors.
private func same(_ t: CATransform3D, _ m: Math4, _ tolerance: Double = 1e-9) -> Bool {
    let ca: [[CGFloat]] = [[t.m11, t.m12, t.m13, t.m14], [t.m21, t.m22, t.m23, t.m24],
                           [t.m31, t.m32, t.m33, t.m34], [t.m41, t.m42, t.m43, t.m44]]
    return (0..<4).allSatisfy { i in (0..<4).allSatisfy { j in abs(Double(ca[i][j]) - m[j][i]) <= tolerance } }
}

/// A point through a layer transform (row vector, then the perspective divide).
private func map(_ t: CATransform3D, _ x: CGFloat, _ y: CGFloat, _ z: CGFloat = 0) -> (CGFloat, CGFloat, CGFloat) {
    let w = x * t.m14 + y * t.m24 + z * t.m34 + t.m44
    return ((x * t.m11 + y * t.m21 + z * t.m31 + t.m41) / w,
            (x * t.m12 + y * t.m22 + z * t.m32 + t.m42) / w,
            (x * t.m13 + y * t.m23 + z * t.m33 + t.m43) / w)
}

private func near(_ a: (CGFloat, CGFloat, CGFloat), _ b: (CGFloat, CGFloat, CGFloat)) -> Bool {
    abs(a.0 - b.0) < 1e-6 && abs(a.1 - b.1) < 1e-6 && abs(a.2 - b.2) < 1e-6
}

private func fn(_ op: P.CssTransform3Op, _ args: [Float]) -> CATransform3D {
    P.Transforms3D.function(op: op.rawValue, args)!
}

@Test func translateScaleSkewPerspectiveAndMatricesAreCSSs() {
    #expect(same(fn(.translate, [10, -4, 6]), [[1, 0, 0, 10], [0, 1, 0, -4], [0, 0, 1, 6], [0, 0, 0, 1]]))
    #expect(same(fn(.scale, [2, 0.5, 3]), [[2, 0, 0, 0], [0, 0.5, 0, 0], [0, 0, 3, 0], [0, 0, 0, 1]]))
    let (ax, ay) = (20.0, -35.0)
    let tx = tan(ax * .pi / 180), ty = tan(ay * .pi / 180)
    #expect(same(fn(.skew, [Float(ax), Float(ay)]), [[1, tx, 0, 0], [ty, 1, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]], 1e-6))
    #expect(same(fn(.perspective, [400]), [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, -1.0 / 400, 1]], 1e-9))
    #expect(same(fn(.perspective, [0]), [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]]), "perspective(0) is none")
    #expect(same(fn(.matrix, [1, 2, 3, 4, 5, 6]), [[1, 3, 0, 5], [2, 4, 0, 6], [0, 0, 1, 0], [0, 0, 0, 1]]))
    let a = (1...16).map(Float.init)
    #expect(same(fn(.matrix3d, a), (0..<4).map { r in (0..<4).map { c in Double(a[c * 4 + r]) } }))
}

@Test func rotateAboutZTurnsClockwiseOnTheScreen() {
    #expect(near(map(fn(.rotate, [0, 0, 1, 90]), 1, 0), (0, 1, 0)))
    #expect(same(fn(.rotate, [0, 0, 0, 90]), [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]]), "no rotation about a zero axis")
}

@Test func theIndividualTransformsComposeBeforeTheList() {
    var t = P.ViewTransform()
    _ = t.set(SID.translate, .transform3([P.Transform3Function(.translate, [10, 0, 0])]))
    _ = t.set(SID.rotate, .transform3([P.Transform3Function(.rotate, [0, 0, 1, 90])]))
    _ = t.set(SID.scale, .transform3([P.Transform3Function(.scale, [2, 2, 1])]))
    _ = t.set(SID.transform, .transform3([P.Transform3Function(.translate, [1, 0, 0])]))
    #expect(near(map(t.matrix(size: CGSize(width: 40, height: 40)), 0, 0), (10, 2, 0)))
    #expect(near(map(P.Transforms3D.matrix(.transform3([P.Transform3Function(.translate, [1, 0, 0]),
                                                         P.Transform3Function(.scale, [3, 3, 1])])), 1, 0), (4, 0, 0)))
    #expect(CATransform3DIsIdentity(P.ViewTransform().matrix(size: CGSize(width: 10, height: 10))))
}

@Test func theOriginIsFoldedIntoTheMatrix() {
    var t = P.ViewTransform()
    _ = t.set(SID.rotate, .transform3([P.Transform3Function(.rotate, [0, 0, 1, 90])]))
    _ = t.set(SID.transformOrigin, .numbers([0, 0, 0]))
    let size = CGSize(width: 100, height: 50)
    let m = t.matrix(size: size)
    #expect(near(map(m, 50, -25), (-50, 75, 0)), "top right → (0, 100)")
    #expect(near(map(m, -50, -25), (-50, -25, 0)), "the origin stays")
    var z = P.ViewTransform()
    _ = z.set(SID.rotate, .transform3([P.Transform3Function(.rotate, [0, 1, 0, 90])]))
    _ = z.set(SID.transformOrigin, .numbers([50, 25, -10]))
    #expect(near(map(z.matrix(size: size), 0, 0), (10, 0, -10)))
}

// MARK: - Gradients

@MainActor @Test func opaqueSRGBStopsAreNotDensified() {
    let stops = P.GradientRamp.resolve([P.GradientStop(position: 0, color: red), P.GradientStop(position: 1, color: blue)],
                                       traits: UITraitCollection())
    #expect(P.GradientRamp.densified(stops, space: .srgb, hue: .shorter, luminance: false).count == 2)
    let oklab = P.GradientRamp.densified(stops, space: .oklab, hue: .shorter, luminance: false)
    #expect(oklab.count == P.GradientRamp.segments + 1)
    let mid = oklab[P.GradientRamp.segments / 2].color.components ?? []
    #expect(abs(mid[0] - 0.55) < 0.01 && abs(mid[1] - 0.326) < 0.01 && abs(mid[2] - 0.637) < 0.01, "oklab's purple: \(mid)")
}

@MainActor @Test func gradientGeometryAsCoreAnimationTakesIt() throws {
    let traits = UITraitCollection()
    let tile = P.Frame(x: 0, y: 0, width: 200, height: 100)
    let stops = [P.GradientStop(position: 0, color: red), P.GradientStop(position: 1.5, color: blue)]
    let linear = try #require(P.GradientTile.make(P.Layer(image: .linear(x1: 0, y1: 50, x2: 100, y2: 50), tile: tile, stops: stops),
                                                  size: CGSize(width: 200, height: 100), traits: traits, luminance: false) as? CAGradientLayer)
    #expect(linear.startPoint == CGPoint(x: 0, y: 0.5) && linear.endPoint == CGPoint(x: 0.75, y: 0.5))
    let radial = try #require(P.GradientTile.make(P.Layer(image: .radial(cx: 100, cy: 50, rx: 100, ry: 50), tile: tile,
                                                          stops: [P.GradientStop(position: 0, color: red), P.GradientStop(position: 1, color: blue)]),
                                                  size: CGSize(width: 200, height: 100), traits: traits, luminance: false) as? CAGradientLayer)
    #expect(radial.type == .radial && radial.startPoint == CGPoint(x: 0.5, y: 0.5) && radial.endPoint == CGPoint(x: 1, y: 1))
}

@MainActor @Test func backgroundLayersAreAContainerOverTheBackground() {
    let v = box(200, 100)
    let layer = P.Layer(image: .linear(x1: 0, y1: 0, x2: 200, y2: 0), tile: P.Frame(x: 0, y: 0, width: 200, height: 100),
                        repeatX: 1, repeatY: 1, stops: [P.GradientStop(position: 0, color: red), P.GradientStop(position: 1, color: blue)])
    apply(v, [(SID.backgroundColor, gray), (SID.backgroundImage, .layers([layer]))])
    #expect(v.layer.sublayers?.contains { $0.name == "css.box.layers" } == true)
    apply(v, [(SID.backgroundImage, .null)])
    #expect(v.layer.sublayers?.contains { $0.name == "css.box.layers" } != true)
}

@MainActor @Test func staticViewsSkipTraitObservationAndSubscribeLazilyWhenDynamic() {
    let v = box(100, 50)
    apply(v, [(SID.backgroundColor, gray), (SID.borderRadius.lowerBound, .number(8))])
    #expect(P.ViewPaint.existing(v)?.observesTraits == false)
    // Transitioning to a dynamic color role subscribes lazily.
    apply(v, [(SID.backgroundColor, .colorRole(0))])
    #expect(P.ViewPaint.existing(v)?.observesTraits == true)

    let l = UILabel(frame: CGRect(x: 0, y: 0, width: 100, height: 30))
    l.text = "Hello"
    apply(l, [(SID.color, red), (SID.fontSize, .number(14))])
    #expect(P.ViewPaint.existing(l)?.observesTraits == false)
    apply(l, [(SID.fontSize, .textStyle(4))])
    #expect(P.ViewPaint.existing(l)?.observesTraits == true)
}

@MainActor @Test func boundsChangedFastPathKeepsExactCornerRadius() {
    let v = box(200, 100)
    let r = P.StyleValue.number(12)
    apply(v, [
        (SID.backgroundColor, gray),
        (SID.borderRadius.lowerBound, r),
        (SID.borderRadius.lowerBound + 1, r),
        (SID.borderRadius.lowerBound + 2, r),
        (SID.borderRadius.lowerBound + 3, r),
    ])
    #expect(v.layer.cornerRadius == 12)
    // Growing to 250x120 keeps fitted radius 12 (fast path).
    v.bounds = CGRect(x: 0, y: 0, width: 250, height: 120)
    P.resized(v)
    #expect(v.layer.cornerRadius == 12)
    // Shrinking to 20x10 clamps fitted radius to 5.
    v.bounds = CGRect(x: 0, y: 0, width: 20, height: 10)
    P.resized(v)
    #expect(v.layer.cornerRadius == 5)
}

@MainActor @Test func labelTextDeclaredBitmaskMatchesStylesOneToOne() {
    var union: UInt64 = 0
    for sid in P.LabelText.styles {
        let bit = P.LabelText.declaredBit(for: sid)
        #expect(bit != 0 && bit.nonzeroBitCount == 1, "SID \(sid) must map to a single bit")
        #expect((union & bit) == 0, "SID \(sid) collides with another bit")
        union |= bit
    }
    #expect(union.nonzeroBitCount == P.LabelText.styles.count)
    #expect(P.LabelText.declaredBit(for: SID.backgroundColor) == 0)
}

@MainActor @Test func labelTextFastPathPreservesParagraphStyleAndCachesStaticColorsAndFonts() {
    let l = UILabel(frame: CGRect(x: 0, y: 0, width: 120, height: 30))
    l.text = "Plain"
    apply(l, [(SID.color, red), (SID.fontSize, .number(15)), (SID.fontWeight, .number(600))])
    let attrs = l.attributedText?.attributes(at: 0, effectiveRange: nil)
    #expect(attrs?[.paragraphStyle] is NSParagraphStyle)
    // Static rgba color uses the cached UIColor instance.
    let c1 = P.ColorRoles.color(.rgba(r: 10, g: 20, b: 30, a: 255))
    let c2 = P.ColorRoles.color(.rgba(r: 10, g: 20, b: 30, a: 255))
    #expect(c1 != nil && c1 === c2)
    // Dynamic color resolves through traits to suppress vibrancy.
    apply(l, [(SID.color, .colorRole(0))])
    let dynAttrs = l.attributedText?.attributes(at: 0, effectiveRange: nil)
    #expect(dynAttrs?[.foregroundColor] is UIColor)
    // FontCache hit and clear.
    var spec = P.TextSpec()
    spec.fontSize = .number(15)
    spec.fontWeight = .number(600)
    let base = UIFont.systemFont(ofSize: 17)
    let f1 = spec.font(base: base, category: .large)
    let f2 = spec.font(base: base, category: .large)
    #expect(f1 === f2)
    P.FontCache.clear()
    let f3 = spec.font(base: base, category: .large)
    #expect(f3.pointSize == 15)
}
#endif
