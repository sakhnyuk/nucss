// Border and outline styles as CSS draws them (CSS Backgrounds 3 §4.3, CSS UI 4 §4):
// `dashed` and `dotted` stroke a side's centerline with a pattern fitted to its length, dashes
// and dots at both ends as Chromium draws them; `double` fills two bands of a third of the
// width; `groove`, `ridge`, `inset` and `outset` fill the side (or its two halves) with the
// darker and lighter shades of the color, as Chromium and WebKit shade them. A side keeps the
// joins of `BoxPaths.sides`: neighbouring sides meet along the corner diagonals.
//
// An outline is a border of its own geometry: the border box grown by `outline-offset` plus its
// width, the corners' radii grown with it (a square corner stays square), drawn by the same
// pieces outside the border edge.

internal import UIKit

extension CssPaint {
    /// One shape layer of a border drawn in a style: its path for a geometry (so a radius transition
    /// can draw it at every frame), filled or stroked, and its color.
    struct BorderPiece {
        enum Paint: Equatable {
            case fill
            /// A centerline stroked `width` wide with a dash pattern; `round` caps draw dots.
            case stroke(width: CGFloat, dash: [CGFloat], round: Bool)
        }

        let path: (BoxGeometry) -> CGPath
        let paint: Paint
        let color: UIColor
    }

    enum BorderPieces {
        /// Whether a `LineStyle` code is drawn as a solid ring by the painter's color groups (`null`
        /// and an unknown code are `solid`; `none` and `hidden` never come with a width).
        static func isSolid(_ style: UInt16) -> Bool {
            switch CssLineStyle(rawValue: style) {
            case .dashed?, .dotted?, .double?, .groove?, .ridge?, .inset?, .outset?: false
            default: true
            }
        }

        /// The pieces of the sides `sides` of `g`, each in its style and color; a side in a solid
        /// style gives none (the painter draws it). `offset` moves every path (an outline's geometry
        /// starts outside the border box).
        static func pieces(_ g: BoxGeometry, styles: [UInt16], colors: [UIColor], sides: [BoxGeometry.Side],
                           continuous: Bool, offset: CGPoint = .zero) -> [BorderPiece] {
            var out: [BorderPiece] = []
            for side in sides {
                let w = g.widths[side.rawValue]
                guard w > 0 else { continue }
                let color = colors[side.rawValue]
                let moved: (@escaping (BoxGeometry) -> CGPath) -> (BoxGeometry) -> CGPath = { f in
                    offset == .zero ? f : { Self.translated(f($0), by: offset) }
                }
                switch CssLineStyle(rawValue: styles[side.rawValue]) {
                case .dashed?, .dotted?:
                    let dotted = styles[side.rawValue] == CssLineStyle.dotted.rawValue
                    let line = centerline(g, side, continuous: continuous)
                    let length = Self.length(of: line)
                    guard let pattern = dotted ? dotPattern(length: length, width: w) : dashPattern(length: length, width: w) else {
                        // Too short for a pattern: the side is solid, as browsers draw it.
                        out.append(BorderPiece(path: moved { BoxPaths.sides($0, [side], continuous: continuous) }, paint: .fill, color: color))
                        continue
                    }
                    out.append(BorderPiece(path: moved { centerline($0, side, continuous: continuous) },
                                           paint: .stroke(width: CGFloat(w), dash: pattern, round: dotted), color: color))
                case .double? where w >= 3:
                    // Two lines of a third of the width each, the space between them the third left.
                    out.append(BorderPiece(path: moved { band($0, from: [0, 0, 0, 0], width: $0.widths.map { $0 / 3 }, side, continuous: continuous) },
                                           paint: .fill, color: color))
                    out.append(BorderPiece(path: moved { band($0, from: $0.widths.map { 2 * $0 / 3 }, width: $0.widths.map { $0 / 3 }, side, continuous: continuous) },
                                           paint: .fill, color: color))
                case .groove?, .ridge?:
                    // Two halves, shaded as `inset` then `outset` (`groove`), or the other way round.
                    let groove = styles[side.rawValue] == CssLineStyle.groove.rawValue
                    let outer = Shading.color(color, side: side, inset: groove)
                    let inner = Shading.color(color, side: side, inset: !groove)
                    out.append(BorderPiece(path: moved { band($0, from: [0, 0, 0, 0], width: $0.widths.map { $0 / 2 }, side, continuous: continuous) },
                                           paint: .fill, color: outer))
                    out.append(BorderPiece(path: moved { band($0, from: $0.widths.map { $0 / 2 }, width: $0.widths.map { $0 / 2 }, side, continuous: continuous) },
                                           paint: .fill, color: inner))
                case .inset?, .outset?:
                    let inset = styles[side.rawValue] == CssLineStyle.inset.rawValue
                    out.append(BorderPiece(path: moved { BoxPaths.sides($0, [side], continuous: continuous) }, paint: .fill,
                                           color: Shading.color(color, side: side, inset: inset)))
                default:
                    // `solid`, a thin `double` (browsers draw it solid below 3 pt), an unknown code.
                    out.append(BorderPiece(path: moved { BoxPaths.sides($0, [side], continuous: continuous) }, paint: .fill, color: color))
                }
            }
            return out
        }

        // MARK: Bands and centerlines

        /// The box `g` inset by `d` per side (top, right, bottom, left): its rectangle's origin and
        /// its geometry, the radii less the inset (CSS's inner radii), with border widths `w`.
        static func inset(_ g: BoxGeometry, by d: [Double], widths w: [Double]) -> (origin: CGPoint, geometry: BoxGeometry) {
            let radii = [
                CornerRadius(g.radii[0].x - d[3], g.radii[0].y - d[0]),
                CornerRadius(g.radii[1].x - d[1], g.radii[1].y - d[0]),
                CornerRadius(g.radii[2].x - d[1], g.radii[2].y - d[2]),
                CornerRadius(g.radii[3].x - d[3], g.radii[3].y - d[2]),
            ].enumerated().map { g.radii[$0.offset].isZero || $0.element.isZero ? CornerRadius.zero : $0.element }
            let inner = BoxGeometry(width: g.width - d[1] - d[3], height: g.height - d[0] - d[2], widths: w, radii: radii)
            return (CGPoint(x: d[3], y: d[0]), inner)
        }

        /// The part of side `side` between the box inset by `from` and that inset grown by `width`
        /// inward: one band of a `double`, `groove` or `ridge` border.
        static func band(_ g: BoxGeometry, from: [Double], width: [Double], _ side: BoxGeometry.Side, continuous: Bool) -> CGPath {
            let (origin, inner) = inset(g, by: from, widths: width)
            return translated(BoxPaths.sides(inner, [side], continuous: continuous), by: origin)
        }

        /// The line halfway through side `side`, from the join with the side before it to the join
        /// with the side after it, along the corners' curves halfway between the outer and the inner
        /// edge, clockwise.
        static func centerline(_ g: BoxGeometry, _ side: BoxGeometry.Side, continuous: Bool) -> CGPath {
            let p = CGMutablePath()
            guard g.width > 0, g.height > 0 else { return p }
            let half = g.widths.map { $0 / 2 }
            let (origin, mid) = inset(g, by: half, widths: half)
            let i = g.inner
            let corners = BoxPaths.corners(x: Double(origin.x), y: Double(origin.y), width: mid.width, height: mid.height,
                                           radii: mid.radii, continuous: continuous)
            let o = [CGPoint(x: 0, y: 0), CGPoint(x: g.width, y: 0), CGPoint(x: g.width, y: g.height), CGPoint(x: 0, y: g.height)]
            let n = [CGPoint(x: i.x, y: i.y), CGPoint(x: i.x + i.width, y: i.y),
                     CGPoint(x: i.x + i.width, y: i.y + i.height), CGPoint(x: i.x, y: i.y + i.height)]
            let a = corners[side.rawValue].split(at: BoxPaths.crossing(corners[side.rawValue], from: o[side.rawValue], to: n[side.rawValue])).after
            let k = (side.rawValue + 1) % 4
            let b = corners[k].split(at: BoxPaths.crossing(corners[k], from: o[k], to: n[k])).before
            p.move(to: a.start)
            for s in a.segments { p.addCurve(to: s.to, control1: s.c1, control2: s.c2) }
            p.addLine(to: b.start)
            for s in b.segments { p.addCurve(to: s.to, control1: s.c1, control2: s.c2) }
            return p
        }

        static func translated(_ path: CGPath, by d: CGPoint) -> CGPath {
            var t = CGAffineTransform(translationX: d.x, y: d.y)
            return path.copy(using: &t) ?? path
        }

        /// The length of a path of lines and cubics (each cubic flattened in 24 pieces).
        static func length(of path: CGPath) -> Double {
            var total = 0.0
            var start = CGPoint.zero, last = CGPoint.zero
            func dist(_ a: CGPoint, _ b: CGPoint) -> Double { Double(hypot(b.x - a.x, b.y - a.y)) }
            path.applyWithBlock { e in
                let el = e.pointee
                switch el.type {
                case .moveToPoint:
                    last = el.points[0]
                    start = last
                case .addLineToPoint:
                    total += dist(last, el.points[0])
                    last = el.points[0]
                case .addCurveToPoint:
                    let (c1, c2, to) = (el.points[0], el.points[1], el.points[2])
                    var prev = last
                    for k in 1...24 {
                        let t = CGFloat(k) / 24, m = 1 - t
                        let q = CGPoint(x: m * m * m * last.x + 3 * m * m * t * c1.x + 3 * m * t * t * c2.x + t * t * t * to.x,
                                        y: m * m * m * last.y + 3 * m * m * t * c1.y + 3 * m * t * t * c2.y + t * t * t * to.y)
                        total += dist(prev, q)
                        prev = q
                    }
                    last = to
                case .addQuadCurveToPoint:
                    total += dist(last, el.points[1])
                    last = el.points[1]
                case .closeSubpath:
                    total += dist(last, start)
                    last = start
                @unknown default:
                    break
                }
            }
            return total
        }

        // MARK: Patterns

        /// `dashed`: dashes three widths long with gaps as long, the gaps stretched or shrunk so the
        /// side starts and ends with a dash (Chromium); `nil` when fewer than two dashes fit.
        static func dashPattern(length: Double, width: Double) -> [CGFloat]? {
            let dash = 3 * max(width, 1)
            let n = Int(((length + dash) / (2 * dash)).rounded())
            guard n >= 2 else { return nil }
            let gap = (length - Double(n) * dash) / Double(n - 1)
            guard gap > 0 else { return nil }
            return [CGFloat(dash), CGFloat(gap)]
        }

        /// `dotted`: round dots as wide as the side, about one width apart, a dot at each end: zero
        /// dashes with round caps; `nil` when fewer than two dots fit.
        static func dotPattern(length: Double, width: Double) -> [CGFloat]? {
            let w = max(width, 1)
            let n = Int((length / (2 * w)).rounded())
            guard n >= 1, length > 0 else { return nil }
            return [0, CGFloat(length / Double(n))]
        }
    }

    /// The shades of the 3D border styles (Chromium's `CalculateBorderStyleColor`): `inset` darkens
    /// the top and left sides and lightens the bottom and right ones, `outset` the other way round;
    /// `groove` is an `inset` outer half and an `outset` inner one, `ridge` the reverse. A color that
    /// is already darker than the dark base isn't darkened, one lighter than the light base isn't
    /// lightened. Dynamic: the shade follows the color's appearance.
    enum Shading {
        static func color(_ c: UIColor, side: BoxGeometry.Side, inset: Bool) -> UIColor {
            let darken = (side == .top || side == .left) == inset
            return UIColor { traits in
                let rgba = components(c.resolvedColor(with: traits))
                let out = darken ? dark(rgba) : light(rgba)
                return UIColor(red: out.0, green: out.1, blue: out.2, alpha: out.3)
            }
        }

        typealias RGBA = (CGFloat, CGFloat, CGFloat, CGFloat)

        static func components(_ c: UIColor) -> RGBA {
            var r: CGFloat = 0, g: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
            if !c.getRed(&r, green: &g, blue: &b, alpha: &a) { return (0, 0, 0, 1) }
            return (min(max(r, 0), 1), min(max(g, 0), 1), min(max(b, 0), 1), a)
        }

        private static func distance2(_ c: RGBA, _ to: CGFloat) -> CGFloat {
            let d = (c.0 - to, c.1 - to, c.2 - to)
            return d.0 * d.0 + d.1 * d.1 + d.2 * d.2
        }

        /// Darker: each channel times `(v − ⅓) / v`, `v` the largest; black becomes 0x545454.
        static func dark(_ c: RGBA) -> RGBA {
            let baseDark: CGFloat = 0x20 / 255
            guard distance2(c, 0) > 3 * baseDark * baseDark else { return c }
            let v = max(c.0, c.1, c.2)
            guard v > 0 else { return (0x54 / 255, 0x54 / 255, 0x54 / 255, c.3) }
            let m = max(0, (v - 0.33) / v)
            return (c.0 * m, c.1 * m, c.2 * m, c.3)
        }

        /// Lighter: each channel times `min(1, v + ⅓) / v`; black becomes 0x545454.
        static func light(_ c: RGBA) -> RGBA {
            let baseLight: CGFloat = 0xeb / 255
            guard distance2(c, 1) > 3 * (1 - baseLight) * (1 - baseLight) else { return c }
            let v = max(c.0, c.1, c.2)
            guard v > 0 else { return (0x54 / 255, 0x54 / 255, 0x54 / 255, c.3) }
            let m = min(1, v + 0.33) / v
            return (min(c.0 * m, 1), min(c.1 * m, 1), min(c.2 * m, 1), c.3)
        }
    }

    /// `outline-*` (styles 93–96): drawn outside the border edge plus `outline-offset` (which
    /// may be negative), along the corners, taking no space and no touches, above the view's content
    /// (CSS paints outlines last). It is a layer of the view's own, high in the view's layer
    /// (`zPosition`), so that it follows the view's transform and opacity; the view's own clip lets
    /// it through (`BoxStyle`: a container clips its children in a view of its own, any other view's
    /// mask takes the outline's ring in).
    @MainActor
    final class OutlinePainter {
        let container = CALayer()
        private var pieces: [(layer: CAShapeLayer, piece: BorderPiece)] = []
        /// The ring the outline covers, in the view's coordinates (the view's mask lets it through).
        private(set) var ring: CGPath?

        init() {
            container.name = "css.box.outline"
            // Above the view's content and its children's layers (CSS paints outlines last).
            container.zPosition = 1_000
        }

        /// The geometry of an outline `width` wide at `offset` outside the box `g`.
        static func geometry(_ g: BoxGeometry, width: Double, offset: Double) -> (origin: CGPoint, geometry: BoxGeometry)? {
            let grow = offset + width
            let w = g.width + 2 * grow, h = g.height + 2 * grow
            guard w > 0, h > 0, width > 0 else { return nil }
            let radii = g.radii.map { $0.isZero ? CornerRadius.zero : CornerRadius($0.x + grow, $0.y + grow) }
            return (CGPoint(x: -grow, y: -grow), BoxGeometry(width: w, height: h, widths: [width, width, width, width], radii: radii))
        }

        /// `keep`: at no width the ring's layer stays, with nothing in it (its width animates).
        func update(_ view: UIView, geometry g: BoxGeometry, width: Double, offset: Double, style: UInt16, color: UIColor,
                    continuous: Bool, keep: Bool = false) {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            defer { CATransaction.commit() }
            container.frame = CGRect(x: 0, y: 0, width: g.width, height: g.height)
            if container.superlayer !== view.layer { view.layer.addSublayer(container) }
            guard let (origin, og) = Self.geometry(g, width: width, offset: offset) else {
                guard keep, BorderPieces.isSolid(style == CssLineStyle.auto.rawValue ? CssLineStyle.solid.rawValue : style) else {
                    clear()
                    return
                }
                let piece = BorderPiece(path: { _ in CGMutablePath() }, paint: .fill, color: color)
                while pieces.count > 1 { pieces.removeLast().layer.removeFromSuperlayer() }
                if pieces.isEmpty {
                    let l = CAShapeLayer()
                    container.addSublayer(l)
                    pieces.append((l, piece))
                }
                pieces[0].piece = piece
                BorderPainting.configure(pieces[0].layer, piece, geometry: g)
                ring = nil
                resolveColors(view)
                return
            }
            // `auto`, the platform's focus ring: a solid ring (iOS has no ring for any view).
            let side = style == CssLineStyle.auto.rawValue ? CssLineStyle.solid.rawValue : style
            let styles = [side, side, side, side]
            let built: [BorderPiece] = BorderPieces.isSolid(side)
                ? [BorderPiece(path: { BorderPieces.translated(BoxPaths.ring($0, continuous: continuous), by: origin) }, paint: .fill, color: color)]
                : BorderPieces.pieces(og, styles: styles, colors: [color, color, color, color], sides: BoxGeometry.Side.allCases,
                                      continuous: continuous, offset: origin)
            while pieces.count > built.count { pieces.removeLast().layer.removeFromSuperlayer() }
            while pieces.count < built.count {
                let l = CAShapeLayer()
                container.addSublayer(l)
                pieces.append((l, built[pieces.count]))
            }
            for k in built.indices {
                pieces[k].piece = built[k]
                BorderPainting.configure(pieces[k].layer, built[k], geometry: og)
            }
            ring = BorderPieces.translated(BoxPaths.ring(og, continuous: continuous), by: origin)
            resolveColors(view)
        }

        func clear() {
            for p in pieces { p.layer.removeFromSuperlayer() }
            pieces = []
            ring = nil
        }

        func remove() {
            clear()
            container.removeFromSuperlayer()
        }

        func resolveColors(_ view: UIView) {
            for p in pieces { BorderPainting.resolve(p.layer, p.piece, traits: view.traitCollection) }
        }

        func setHidden(_ hidden: Bool) {
            if container.isHidden != hidden { container.isHidden = hidden }
        }

        /// The shape layers with what they draw.
        var shapeLayers: [(CAShapeLayer, BorderPiece)] { pieces.map { ($0.layer, $0.piece) } }

        /// The layers and their colors' key paths (a transition of `outline-color`).
        var colorLayers: [(CALayer, String)] {
            pieces.map { ($0.layer, $0.piece.paint == .fill ? "fillColor" : "strokeColor") }
        }
    }

    /// Shape layers of border pieces.
    enum BorderPainting {
        @MainActor static func configure(_ l: CAShapeLayer, _ p: BorderPiece, geometry g: BoxGeometry) {
            l.path = p.path(g)
            switch p.paint {
            case .fill:
                l.fillRule = .evenOdd
                l.lineWidth = 0
                l.lineDashPattern = nil
                l.strokeColor = nil
            case .stroke(let width, let dash, let round):
                l.fillColor = nil
                l.lineWidth = width
                l.lineDashPattern = dash.map { NSNumber(value: Double($0)) }
                l.lineCap = round ? .round : .butt
                l.lineJoin = .round
            }
        }

        @MainActor static func resolve(_ l: CAShapeLayer, _ p: BorderPiece, traits: UITraitCollection) {
            let c = p.color.resolvedColor(with: traits).cgColor
            if p.paint == .fill { l.fillColor = c } else { l.strokeColor = c }
        }
    }
}
