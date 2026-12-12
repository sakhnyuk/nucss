// Not drawn yet: `background-clip: text` (it needs the glyphs of a label's text as a mask); it draws
// nothing. Image layers are an image of the stylesheet's table, drawn at the tile's size (`Images.swift`).
//
// `background-image` and `mask-image` on UIKit (`Layers`): the
// core resolves every layer after layout — its tile, the gradient's line, ellipse or center in
// the tile, the stops fixed up — and the host draws the tiles: a `CAGradientLayer` (`axial`,
// `radial`, `conic`; a repeating linear one as one period's layer repeated along its line, a
// repeating radial or conic one drawn by Core Graphics, `DrawnGradient`) or an image of the
// stylesheet, repeated over the layer's clip box by replicator layers, clipped to that box along
// the corners, blended by `compositingFilter`.
//
// `CAGradientLayer` interpolates gamma-encoded sRGB with straight alpha (the probe's X6); CSS
// interpolates premultiplied, in the layer's space (Oklab for modern colors). So the host
// evaluates the CSS gradient itself (`ColorMath`, the library the core uses) at enough points
// between two stops whenever the two differ there — another space, another alpha, a mask's
// luminance — and gives Core Animation those as stops: between two of them its interpolation
// is CSS's within a fraction of a step. The colors are resolved with the view's traits, and again
// when they change (a stop in a role or a mix follows the theme).

internal import UIKit

extension CssPaint {
    /// The colors of a gradient's stops and the CSS interpolation between them.
    enum GradientRamp {
        typealias Color = (space: ColorSpaceCode, channels: ColorChannels)

        struct Stop {
            var position: Double
            var color: Color
        }

        /// Transparent black: a stop whose color isn't known (an unknown role).
        static let transparent: Color = (.srgb, ColorChannels(0, 0, 0, alpha: 0))

        /// Steps inserted between two stops whose interpolation `CAGradientLayer` doesn't draw.
        static let segments = 16

        /// The stops with their colors under `traits`.
        static func resolve(_ stops: [GradientStop], traits: UITraitCollection) -> [Stop] {
            stops.map { Stop(position: Double($0.position), color: ColorExpressions.channels($0.color, traits: traits) ?? transparent) }
        }

        /// The color a share `t` of the way from `a` to `b`, in `space` by `hue`, premultiplied (CSS
        /// Color 4 §12, CSS Images 4 §3.4).
        static func mix(_ a: Color, _ b: Color, _ t: Double, space: ColorSpaceCode, hue: HueMethod) -> Color {
            (space, ColorMath.mix(space: space, hue: hue, a: a, b: b, share: t, alphaMultiplier: 1))
        }

        /// The gradient's color at `p` on its line: the first stop's before it, the last one's after.
        static func color(at p: Double, _ stops: [Stop], space: ColorSpaceCode, hue: HueMethod) -> Color {
            guard let first = stops.first, let last = stops.last else { return transparent }
            if p <= first.position { return first.color }
            if p >= last.position { return last.color }
            for k in 1..<stops.count where p <= stops[k].position {
                let a = stops[k - 1], b = stops[k]
                let span = b.position - a.position
                return span > 0 ? mix(a.color, b.color, (p - a.position) / span, space: space, hue: hue) : b.color
            }
            return last.color
        }

        /// The stops of a repeating gradient over `range` of its line: its stops again every period
        /// (the distance from the first to the last), as far as the range goes.
        static func repeated(_ stops: [Stop], over range: ClosedRange<Double>, limit: Int = 4_096) -> [Stop] {
            guard let first = stops.first, let last = stops.last else { return stops }
            let period = last.position - first.position
            guard period > 1e-9 else { return stops }
            let k0 = Int(((range.lowerBound - first.position) / period).rounded(.down))
            let k1 = Int(((range.upperBound - first.position) / period).rounded(.up))
            let count = max(k1 - k0, 1)
            guard count * stops.count <= limit else {
                CssPaint.report("a repeating gradient of \(count) periods over its box is drawn with one period: more than \(limit) stops")
                return stops
            }
            var out: [Stop] = []
            for k in k0..<(k0 + count) {
                for s in stops { out.append(Stop(position: s.position + Double(k) * period, color: s.color)) }
            }
            return out
        }

        /// The stops cut to `range`: a stop at each end that falls inside them with the color there.
        static func clipped(_ stops: [Stop], to range: ClosedRange<Double>, space: ColorSpaceCode, hue: HueMethod) -> [Stop] {
            guard !stops.isEmpty else { return stops }
            var out = stops.filter { range.contains($0.position) }
            if stops.first!.position < range.lowerBound {
                out.insert(Stop(position: range.lowerBound, color: color(at: range.lowerBound, stops, space: space, hue: hue)), at: 0)
            }
            if stops.last!.position > range.upperBound {
                out.append(Stop(position: range.upperBound, color: color(at: range.upperBound, stops, space: space, hue: hue)))
            }
            return out
        }

        /// The stops with each run at one position cut to its first and last: CSS's gradient is the
        /// first's color up to the position and the last's after it (CSS Images 3 §3.5.3), and the
        /// ones between show nowhere — Core Animation would draw them over no length, or not at all.
        static func edges(_ stops: [Stop]) -> [Stop] {
            var out: [Stop] = []
            for (k, s) in stops.enumerated() {
                let samePrev = k > 0 && abs(stops[k - 1].position - s.position) <= 1e-9
                let sameNext = k + 1 < stops.count && abs(stops[k + 1].position - s.position) <= 1e-9
                if samePrev && sameNext { continue }
                out.append(s)
            }
            return out
        }

        /// Whether two resolved stops are the exact same color in the exact same space (so no
        /// intermediate stops are needed unless interpolating along the `longer` hue arc).
        static func sameColor(_ a: Color, _ b: Color) -> Bool {
            a.space == b.space && a.channels == b.channels
        }

        /// Whether Core Animation's own interpolation between two stops is CSS's: identical colors
        /// (except `longer` hue, which sweeps the full wheel), or sRGB with the same alpha
        /// (premultiplied is then straight), both in sRGB's gamut, not a mask's luminance.
        static func linear(_ a: Color, _ b: Color, space: ColorSpaceCode, hue: HueMethod, luminance: Bool) -> Bool {
            if hue != .longer, sameColor(a, b) { return true }
            guard space == .srgb, !luminance else { return false }
            let ca = ColorMath.convert(a.channels, from: a.space, to: .srgb), cb = ColorMath.convert(b.channels, from: b.space, to: .srgb)
            func inGamut(_ c: ColorChannels) -> Bool { c.values.allSatisfy { $0 >= -1e-4 && $0 <= 1 + 1e-4 } }
            return abs(ca.alphaValue - cb.alphaValue) < 1e-6 && inGamut(ca) && inGamut(cb)
        }

        /// The stops Core Animation draws: each stop, and between two whose interpolation it doesn't
        /// draw, `segments` steps of CSS's.
        static func densified(_ stops: [Stop], space: ColorSpaceCode, hue: HueMethod, luminance: Bool) -> [(position: Double, color: CGColor)] {
            guard let first = stops.first else { return [] }
            var lastStopColor = first.color
            var lastCG = cgColor(mix(first.color, first.color, 0, space: space, hue: hue), luminance: luminance)
            var out: [(Double, CGColor)] = [(first.position, lastCG)]
            out.reserveCapacity(stops.count)
            for k in 1..<max(stops.count, 1) {
                let a = stops[k - 1], b = stops[k]
                let span = b.position - a.position
                if span > 1e-9, !linear(a.color, b.color, space: space, hue: hue, luminance: luminance) {
                    for i in 1..<segments {
                        let t = Double(i) / Double(segments)
                        out.append((a.position + span * t, cgColor(mix(a.color, b.color, t, space: space, hue: hue), luminance: luminance)))
                    }
                }
                let nextCG = sameColor(b.color, lastStopColor)
                    ? lastCG
                    : cgColor(mix(b.color, b.color, 0, space: space, hue: hue), luminance: luminance)
                lastStopColor = b.color
                lastCG = nextCG
                out.append((b.position, nextCG))
            }
            return out
        }

        /// A color as Core Animation takes it: sRGB, or display-p3 mapped into its gamut where it
        /// leaves sRGB; a mask's luminance as the alpha of black (CSS Masking 1 §7.3: 0.2125 R +
        /// 0.7154 G + 0.0721 B, times alpha).
        static func cgColor(_ c: Color, luminance: Bool = false) -> CGColor {
            let alpha = min(max(c.channels.alphaValue, 0), 1)
            let srgb = ColorMath.convert(c.channels, from: c.space, to: .srgb).values
            if luminance {
                let v = srgb.map { min(max($0, 0), 1) }
                return CGColor(srgbRed: 0, green: 0, blue: 0, alpha: (0.2125 * v[0] + 0.7154 * v[1] + 0.0721 * v[2]) * alpha)
            }
            if srgb.allSatisfy({ $0 >= -1e-4 && $0 <= 1 + 1e-4 }) {
                return CGColor(srgbRed: min(max(srgb[0], 0), 1), green: min(max(srgb[1], 0), 1), blue: min(max(srgb[2], 0), 1), alpha: alpha)
            }
            let p3 = ColorMath.gamutMap(xyz: ColorMath.toXYZ(c.space, c.channels.values), into: .displayP3)
            let space = CGColorSpace(name: CGColorSpace.displayP3)!
            return CGColor(colorSpace: space, components: [p3[0], p3[1], p3[2], alpha].map { CGFloat($0) })
                ?? CGColor(srgbRed: 0, green: 0, blue: 0, alpha: alpha)
        }

        /// The average of the stops' colors, premultiplied in sRGB: a repeating gradient of no length.
        static func average(_ stops: [Stop]) -> Color {
            guard !stops.isEmpty else { return transparent }
            var sum = [0.0, 0.0, 0.0, 0.0]
            for s in stops {
                let c = ColorMath.convert(s.color.channels, from: s.color.space, to: .srgb)
                let a = c.alphaValue
                for i in 0..<3 { sum[i] += c.values[i] * a }
                sum[3] += a
            }
            let n = Double(stops.count)
            let a = sum[3] / n
            return (.srgb, ColorChannels(a > 0 ? sum[0] / n / a : 0, a > 0 ? sum[1] / n / a : 0, a > 0 ? sum[2] / n / a : 0, alpha: a))
        }
    }

    /// One gradient tile as a `CAGradientLayer` (or a one-color layer for a degenerate one).
    enum GradientTile {
        /// The layer of `layer`'s gradient for a tile of `size`, colors under `traits`.
        @MainActor
        static func make(_ layer: Layer, size: CGSize, traits: UITraitCollection, luminance: Bool) -> CALayer {
            let space = ColorSpaceCode.fromWire(layer.space), hue = HueMethod.fromWire(layer.hue)
            var stops = GradientRamp.resolve(layer.stops, traits: traits)
            let w = Double(max(size.width, 1e-6)), h = Double(max(size.height, 1e-6))
            func solid(_ c: GradientRamp.Color) -> CALayer {
                let l = CALayer()
                l.backgroundColor = GradientRamp.cgColor(c, luminance: luminance)
                return l
            }
            guard !stops.isEmpty else { return CALayer() }
            if layer.repeating, stops.last!.position - stops.first!.position <= 1e-9 { return solid(GradientRamp.average(stops)) }
            let g = CAGradientLayer()
            let corners = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]
            switch layer.image {
            case .linear(let x1, let y1, let x2, let y2):
                let (x1, y1, x2, y2) = (Double(x1), Double(y1), Double(x2), Double(y2))
                let dx = x2 - x1, dy = y2 - y1, len2 = dx * dx + dy * dy
                guard len2 > 1e-12 else { return solid(stops.last!.color) }
                if layer.repeating {
                    if let bands = repeatedLinear(stops, from: (x1, y1), along: (dx, dy), corners: corners, space: space, hue: hue, luminance: luminance) {
                        return bands
                    }
                    let ts = corners.map { (($0.0 - x1) * dx + ($0.1 - y1) * dy) / len2 }
                    stops = GradientRamp.repeated(stops, over: ts.min()!...ts.max()!)
                }
                var lo = stops.first!.position, hi = stops.last!.position
                if hi - lo <= 1e-9 {
                    // Every stop at one point (`brand 50%, canvas 50%`): the first color before it,
                    // the last after it, a hard edge between (CSS Images 3 §3.5.3) — over the line's
                    // own length, so the edge stays where it is.
                    lo = min(lo, 0)
                    hi = max(hi, lo + 1)
                } else {
                    // A hard stop at `lo` or `hi` puts two entries at location 0 or 1; `CAGradientLayer`
                    // then extends the inner stop past the endpoint instead of the outer one (CSS Images 3
                    // §3.5.3). Widen `[lo, hi]` whenever the outer pair coincide so the outer color owns
                    // a segment at the boundary while each stop stays at its exact CSS position.
                    let span = hi - lo
                    if stops.count >= 2, stops[1].position - lo <= 1e-9 { lo -= span * 0.1 }
                    if stops.count >= 2, hi - stops[stops.count - 2].position <= 1e-9 { hi += span * 0.1 }
                }
                g.type = .axial
                // Core Animation lays an axial gradient out in the layer's unit square: its lines of one color are
                // perpendicular to `startPoint` → `endPoint` there, which on a box that isn't square is not the line
                // CSS draws in the box's pixels (45deg on a wide box came out nearly flat). CSS's position on the line
                // is t = ((x − x1)·dx + (y − y1)·dy) / |d|²; in unit coordinates (x / w, y / h) its gradient is
                // g = (w·dx, h·dy) / |d|², so one unit of t is g / |g|² there, from (x1 / w, y1 / h) at t = 0.
                let gx = w * dx / len2, gy = h * dy / len2, g2 = gx * gx + gy * gy
                let ux = gx / g2, uy = gy / g2
                g.startPoint = CGPoint(x: x1 / w + ux * lo, y: y1 / h + uy * lo)
                g.endPoint = CGPoint(x: x1 / w + ux * hi, y: y1 / h + uy * hi)
                fill(g, stops, from: lo, to: hi, space: space, hue: hue, luminance: luminance)
            case .radial(let cx, let cy, let rx, let ry):
                let (cx, cy, rx, ry) = (Double(cx), Double(cy), Double(rx), Double(ry))
                guard rx > 1e-9, ry > 1e-9 else { return solid(stops.last!.color) }
                if layer.repeating {
                    let far = corners.map { (pow(($0.0 - cx) / rx, 2) + pow(($0.1 - cy) / ry, 2)).squareRoot() }.max()!
                    stops = GradientRamp.repeated(stops, over: 0...far)
                }
                stops = GradientRamp.clipped(stops, to: 0...Double.greatestFiniteMagnitude, space: space, hue: hue)
                var hi = stops.last!.position
                guard hi > 1e-9 else { return solid(stops.last!.color) }
                if layer.repeating {
                    let ramp = GradientRamp.densified(GradientRamp.edges(stops), space: space, hue: hue, luminance: luminance)
                    return DrawnGradient(.radial(center: CGPoint(x: cx, y: cy), rx: rx * hi, ry: ry * hi),
                                         ramp: ramp.map { ($0.position / hi, $0.color) })
                }
                if stops.count >= 2, hi - stops[stops.count - 2].position <= 1e-9 {
                    hi *= 1.1
                }
                g.type = .radial
                // The ending ellipse's radii are the distance from `startPoint` to `endPoint` per axis.
                g.startPoint = CGPoint(x: cx / w, y: cy / h)
                g.endPoint = CGPoint(x: (cx + rx * hi) / w, y: (cy + ry * hi) / h)
                fill(g, stops, from: 0, to: hi, space: space, hue: hue, luminance: luminance)
            case .conic(let cx, let cy, let from):
                let (cx, cy) = (Double(cx), Double(cy))
                if layer.repeating { stops = GradientRamp.repeated(stops, over: 0...1) }
                stops = GradientRamp.clipped(stops, to: 0...1, space: space, hue: hue)
                if layer.repeating {
                    let ramp = GradientRamp.densified(GradientRamp.edges(stops), space: space, hue: hue, luminance: luminance)
                    return DrawnGradient(.conic(center: CGPoint(x: cx, y: cy), from: Double(from) * .pi / 180), ramp: ramp)
                }
                g.type = .conic
                // The center, and the start angle as the direction to `endPoint`, clockwise (X6): CSS's
                // `from θ`, clockwise from up.
                let theta = Double(from) * .pi / 180
                let reach = max(w, h)
                g.startPoint = CGPoint(x: cx / w, y: cy / h)
                g.endPoint = CGPoint(x: (cx + sin(theta) * reach) / w, y: (cy - cos(theta) * reach) / h)
                fill(g, stops, from: 0, to: 1, space: space, hue: hue, luminance: luminance)
            case .image:
                return CALayer()
            }
            return g
        }

        /// A repeating linear gradient as one period's ramp repeated along its line (a `CAReplicatorLayer` turned to the
        /// line's angle, in a layer that clips to the tile), so each ramp spans one period. Core Animation draws a
        /// gradient from a ramp of limited resolution: one ramp of every period lost what is thin against its whole length
        /// (a 1px line every 64px down 960px was missing over the first periods and blurred after). `nil` when the tile
        /// holds one period or fewer, or more than `limit`: the single ramp then.
        @MainActor
        private static func repeatedLinear(_ stops: [GradientRamp.Stop], from start: (Double, Double), along d: (Double, Double),
                                           corners: [(Double, Double)], space: ColorSpaceCode, hue: HueMethod,
                                           luminance: Bool, limit: Int = 4_096) -> CALayer? {
            let length = (d.0 * d.0 + d.1 * d.1).squareRoot()
            let first = stops.first!.position, period = stops.last!.position - first
            let periodPx = period * length
            guard length > 1e-9, periodPx > 1e-6 else { return nil }
            // u along the line, n across it; the tile's corners in those axes, from the line's start, px.
            let u = (d.0 / length, d.1 / length), n = (-d.1 / length, d.0 / length)
            let along = corners.map { ($0.0 - start.0) * u.0 + ($0.1 - start.1) * u.1 }
            let across = corners.map { ($0.0 - start.0) * n.0 + ($0.1 - start.1) * n.1 }
            let k0 = ((along.min()! - first * length) / periodPx).rounded(.down)
            let k1 = ((along.max()! - first * length) / periodPx).rounded(.up)
            let count = Int(k1 - k0)
            guard count >= 2, count <= limit else { return nil }
            let width = across.max()! - across.min()!
            let band = CAGradientLayer()
            band.type = .axial
            band.frame = CGRect(x: 0, y: 0, width: periodPx, height: width)
            band.startPoint = CGPoint(x: 0, y: 0.5)
            band.endPoint = CGPoint(x: 1, y: 0.5)
            fill(band, stops, from: first, to: first + period, space: space, hue: hue, luminance: luminance)
            let bands = CAReplicatorLayer()
            bands.instanceCount = count
            bands.instanceTransform = CATransform3DMakeTranslation(periodPx, 0, 0)
            bands.anchorPoint = .zero
            bands.bounds = CGRect(x: 0, y: 0, width: periodPx * Double(count), height: width)
            // The bands' (0, 0) at the first period's start on the line, at the near side across it; x along u, y along n.
            let o = first * length + k0 * periodPx, v = across.min()!
            bands.position = CGPoint(x: start.0 + u.0 * o + n.0 * v, y: start.1 + u.1 * o + n.1 * v)
            bands.setAffineTransform(CGAffineTransform(a: u.0, b: u.1, c: n.0, d: n.1, tx: 0, ty: 0))
            bands.addSublayer(band)
            let tile = CALayer()
            tile.masksToBounds = true
            tile.addSublayer(bands)
            return tile
        }

        @MainActor
        private static func fill(_ g: CAGradientLayer, _ stops: [GradientRamp.Stop], from lo: Double, to hi: Double,
                                 space: ColorSpaceCode, hue: HueMethod, luminance: Bool) {
            let ramp = GradientRamp.densified(GradientRamp.edges(stops), space: space, hue: hue, luminance: luminance)
            g.colors = ramp.map(\.color)
            g.locations = ramp.map { NSNumber(value: ($0.position - lo) / (hi - lo)) }
        }
    }

    /// A repeating radial or conic gradient drawn by Core Graphics into the tile's own layer, at its scale. One
    /// `CAGradientLayer` over every period loses what is thin against the whole ramp (Core Animation draws a gradient
    /// from a ramp of limited resolution: 1px rings every 16px, 2deg rays every 10deg came out washed out). A radial
    /// gradient is Core Graphics' own (its ramp holds), stretched to the ellipse; a conic one is wedges: one per run of
    /// one color, and a color change in steps of half a degree at most, each over the next one's start so no seam
    /// shows (Core Graphics' conic gradient loses thin rays too, and is iOS 17's).
    final class DrawnGradient: CALayer {
        enum Shape {
            /// `rx` × `ry` is the ellipse that position 1 of the ramp reaches.
            case radial(center: CGPoint, rx: Double, ry: Double)
            /// `from` in radians, clockwise from up; positions are shares of a turn.
            case conic(center: CGPoint, from: Double)
        }

        private var shape: Shape = .conic(center: .zero, from: 0)
        private var ramp: [(position: Double, color: CGColor)] = []

        init(_ shape: Shape, ramp: [(position: Double, color: CGColor)]) {
            self.shape = shape
            self.ramp = ramp
            super.init()
            needsDisplayOnBoundsChange = true
            setNeedsDisplay()
        }

        override init(layer: Any) {
            if let other = layer as? DrawnGradient {
                shape = other.shape
                ramp = other.ramp
            }
            super.init(layer: layer)
        }

        @available(*, unavailable)
        required init?(coder: NSCoder) { fatalError("not used") }

        override func draw(in ctx: CGContext) {
            guard let first = ramp.first else { return }
            ctx.setShouldAntialias(true)
            switch shape {
            case .radial(let center, let rx, let ry):
                guard rx > 1e-9, ry > 1e-9,
                      let space = CGColorSpace(name: CGColorSpace.extendedSRGB),
                      let gradient = CGGradient(colorsSpace: space, colors: ramp.map(\.color) as CFArray,
                                                locations: ramp.map { CGFloat(min(max($0.position, 0), 1)) }) else { return }
                ctx.saveGState()
                ctx.translateBy(x: center.x, y: center.y)
                ctx.scaleBy(x: 1, y: ry / rx)
                ctx.drawRadialGradient(gradient, startCenter: .zero, startRadius: 0, endCenter: .zero, endRadius: rx,
                                       options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
                ctx.restoreGState()
            case .conic(let center, let from):
                let b = bounds
                let reach = [CGPoint(x: b.minX, y: b.minY), CGPoint(x: b.maxX, y: b.minY), CGPoint(x: b.maxX, y: b.maxY), CGPoint(x: b.minX, y: b.maxY)]
                    .map { hypot($0.x - center.x, $0.y - center.y) }.max()! + 1
                // Up, clockwise: in the layer's top-left coordinates an angle grows toward +y, which is clockwise.
                func angle(_ p: Double) -> CGFloat { CGFloat(from + 2 * .pi * p - .pi / 2) }
                let overlap = 0.1 / 360
                func wedge(_ p0: Double, _ p1: Double, _ color: CGColor, last: Bool) {
                    guard p1 > p0 else { return }
                    let path = CGMutablePath()
                    path.move(to: center)
                    path.addArc(center: center, radius: reach, startAngle: angle(p0), endAngle: angle(last ? p1 : p1 + overlap), clockwise: false)
                    path.closeSubpath()
                    ctx.addPath(path)
                    ctx.setFillColor(color)
                    ctx.fillPath()
                }
                if ramp.count == 1 { wedge(0, 1, first.color, last: true); return }
                // Fast path for flat opaque hard-edged repeating conics (e.g. brushed titanium's 720 bands):
                // fill the layer with the first color once, then draw one combined path per remaining color.
                var allFlatOpaque = true
                var palette: [CGColor] = []
                for k in 1..<ramp.count {
                    let a = ramp[k - 1], z = ramp[k]
                    guard z.position - a.position > 1e-12 else { continue }
                    if a.color != z.color || a.color.alpha < 1 - 1e-4 {
                        allFlatOpaque = false
                        break
                    }
                    if !palette.contains(a.color) {
                        palette.append(a.color)
                        if palette.count > 2 {
                            allFlatOpaque = false
                            break
                        }
                    }
                }
                if allFlatOpaque, !palette.isEmpty {
                    ctx.setFillColor(palette[0])
                    ctx.fill(b)
                    if palette.count == 2 {
                        let path = CGMutablePath()
                        for k in 1..<ramp.count {
                            let a = ramp[k - 1], z = ramp[k]
                            guard z.position - a.position > 1e-12, a.color == palette[1] else { continue }
                            path.move(to: center)
                            path.addArc(center: center, radius: reach, startAngle: angle(a.position), endAngle: angle(z.position), clockwise: false)
                            path.closeSubpath()
                        }
                        if !path.isEmpty {
                            ctx.addPath(path)
                            ctx.setFillColor(palette[1])
                            ctx.fillPath()
                        }
                    }
                    return
                }
                let extended = CGColorSpace(name: CGColorSpace.extendedSRGB)!
                for k in 1..<ramp.count {
                    let a = ramp[k - 1], z = ramp[k]
                    let span = z.position - a.position
                    guard span > 1e-12 else { continue }
                    let last = k == ramp.count - 1
                    if a.color == z.color {
                        wedge(a.position, z.position, a.color, last: last)
                        continue
                    }
                    let ca = a.color.converted(to: extended, intent: .defaultIntent, options: nil)?.components
                    let cz = z.color.converted(to: extended, intent: .defaultIntent, options: nil)?.components
                    guard let ca, let cz, ca.count == 4, cz.count == 4, ca != cz else {
                        wedge(a.position, z.position, a.color, last: last)
                        continue
                    }
                    let steps = max(Int((span * 720).rounded(.up)), 1)
                    for i in 0..<steps {
                        let t0 = Double(i) / Double(steps), t1 = Double(i + 1) / Double(steps), tm = (t0 + t1) / 2
                        let c = (0..<4).map { ca[$0] + (cz[$0] - ca[$0]) * CGFloat(tm) }
                        let color = CGColor(colorSpace: extended, components: c) ?? a.color
                        wedge(a.position + span * t0, a.position + span * t1, color, last: last && i == steps - 1)
                    }
                }
            }
        }
    }

    /// Core Animation's names of CSS's blend modes (`compositingFilter`, X2; SwiftUI's
    /// `.blendMode()` sets the same strings): `nil` for `normal` and an unknown code.
    enum BlendNames {
        static func name(_ code: UInt16) -> String? {
            switch CssBlendMode(rawValue: code) {
            case .multiply?: "multiplyBlendMode"
            case .screen?: "screenBlendMode"
            case .overlay?: "overlayBlendMode"
            case .darken?: "darkenBlendMode"
            case .lighten?: "lightenBlendMode"
            case .colorDodge?: "colorDodgeBlendMode"
            case .colorBurn?: "colorBurnBlendMode"
            case .hardLight?: "hardLightBlendMode"
            case .softLight?: "softLightBlendMode"
            case .difference?: "differenceBlendMode"
            case .exclusion?: "exclusionBlendMode"
            case .hue?: "hueBlendMode"
            case .saturation?: "saturationBlendMode"
            case .color?: "colorBlendMode"
            case .luminosity?: "luminosityBlendMode"
            case .plusLighter?: "plusL"
            default: nil
            }
        }

        /// `mask-composite` of a layer over the ones under it, as Porter-Duff operators: `add` is
        /// source-over (`nil`), `subtract` source-out, `intersect` source-in, `exclude` xor.
        static func composite(_ code: UInt8) -> String? {
            switch CssMaskComposite(rawValue: code) {
            case .subtract?: "sourceOut"
            case .intersect?: "sourceIn"
            case .exclude?: "xor"
            default: nil
            }
        }
    }

    /// The boxes a layer clips to (CSS Backgrounds 3 §3.7): the border box, the padding box and the
    /// content box, each along its corners.
    struct LayerBoxes: Equatable {
        var geometry: BoxGeometry
        /// The used padding (only a view that draws its own content knows it).
        var padding: UIEdgeInsets
        var continuous: Bool

        /// The box of a `CssLayerClip` code (`text` and an unknown one: the border box).
        func box(_ clip: UInt8) -> (rect: CGRect, radii: [CornerRadius]) {
            let g = geometry
            switch CssLayerClip(rawValue: clip) {
            case .paddingBox?:
                let i = g.inner
                return (CGRect(x: i.x, y: i.y, width: i.width, height: i.height), g.innerRadii)
            case .contentBox?:
                let p = padding
                let d = [g.widths[0] + Double(p.top), g.widths[1] + Double(p.right), g.widths[2] + Double(p.bottom), g.widths[3] + Double(p.left)]
                let (origin, inner) = BorderPieces.inset(g, by: d, widths: [0, 0, 0, 0])
                return (CGRect(x: origin.x, y: origin.y, width: inner.width, height: inner.height), inner.radii)
            default:
                return (CGRect(x: 0, y: 0, width: g.width, height: g.height), g.radii)
            }
        }

        func path(_ clip: UInt8) -> CGPath {
            let b = box(clip)
            return BoxPaths.rect(x: Double(b.rect.minX), y: Double(b.rect.minY), width: Double(b.rect.width), height: Double(b.rect.height),
                                 radii: b.radii, continuous: continuous)
        }
    }

    /// Draws the layers of `background-image` (or, `mask`, of `mask-image`) in one container layer,
    /// the first on top. Each layer is clipped to its box, its tiles repeated over that box.
    /// The traits a colour of the painter's is resolved under (`UIColor.resolvedColor(with:)` of a system colour, the
    /// light or dark side of an asset colour): what decides whether layers drawn under other traits would look
    /// otherwise. `UITraitCollection.hasDifferentColorAppearance` also counts traits no colour of ours reads — a
    /// container's own (a navigation controller's floating bar adds one once a pushed screen is in the window), the HDR
    /// headroom — and would draw a box's layers again for nothing.
    struct ColorTraits: Equatable {
        let style: UIUserInterfaceStyle
        let contrast: UIAccessibilityContrast
        let level: UIUserInterfaceLevel
        let active: UIUserInterfaceActiveAppearance
        let gamut: UIDisplayGamut

        init(_ traits: UITraitCollection) {
            style = traits.userInterfaceStyle
            contrast = traits.accessibilityContrast
            level = traits.userInterfaceLevel
            active = traits.activeAppearance
            gamut = traits.displayGamut
        }
    }

    /// Paints CSS `background-image` or `mask-image` layer stacks into `container`.
    ///
    /// When all non-mask, non-blended background layers share a single non-text clip box, applies
    /// one clip on `container` (preferring hardware `cornerRadius + masksToBounds` for uniform
    /// circular radii, or a single `CAShapeLayer` mask otherwise) instead of N per-layer masks.
    /// Masks, blended layers (whose `compositingFilter` must blend with `background-color` below
    /// `container`), `background-clip: text`, and mixed clip boxes fall back to per-layer clipping.
    @MainActor
    final class LayersPainter {
        let container = CALayer()
        let isMask: Bool
        private(set) var value: [Layer] = []
        /// The number of tile instances one layer may draw.
        static let tileLimit = 10_000
        /// Problems already reported (a missing image, `clip: text` off a text).
        private var reported: Set<String> = []
        /// What the layers were last drawn from. Drawn again from the same, they come out the same,
        /// so they stay: a box drawn again for another reason (the end of a transition of its
        /// `transform`, a radius) doesn't draw its images again, which for a gradient of many bands
        /// takes the main thread for frames.
        private var drawn: (layers: [Layer], boxes: LayerBoxes, colors: ColorTraits, scale: CGFloat)?
        /// A tile of the last drawing waits for its image: the next update draws.
        private var waitsForImage = false

        init(mask: Bool) {
            isMask = mask
            container.name = mask ? "css.mask.layers" : "css.box.layers"
        }

        private static func caCornerMask(_ bits: UInt8) -> CACornerMask {
            var mask: CACornerMask = []
            if (bits & (1 << 0)) != 0 { mask.insert(.layerMinXMinYCorner) }
            if (bits & (1 << 1)) != 0 { mask.insert(.layerMaxXMinYCorner) }
            if (bits & (1 << 2)) != 0 { mask.insert(.layerMaxXMaxYCorner) }
            if (bits & (1 << 3)) != 0 { mask.insert(.layerMinXMaxYCorner) }
            return mask
        }

        /// Draws `layers` for a view of `boxes`, colors under `traits`. `glyphs` makes the mask of a
        /// text's glyphs (`clip: text`); `nil` off a text.
        /// `view`: the view the layers are drawn for, drawn again when an image it waits for arrives.
        func update(_ layers: [Layer], boxes: LayerBoxes, traits: UITraitCollection, scale: CGFloat,
                    glyphs: (() -> CALayer)?, view: UIView? = nil, diagnose: (String) -> Void) {
            // A text's glyphs (`clip: text`) are made again by the caller each time.
            let colors = ColorTraits(traits)
            if glyphs == nil, !waitsForImage, let d = drawn, d.layers == layers, d.boxes == boxes, d.scale == scale,
               d.colors == colors {
                return
            }
            if MotionStats.on { MotionStats.redrawn += 1 }
            waitsForImage = false
            drawn = glyphs == nil ? (layers, boxes, colors, scale) : nil
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            defer { CATransaction.commit() }
            value = layers
            let g = boxes.geometry
            container.frame = CGRect(x: 0, y: 0, width: g.width, height: g.height)

            let anyBlend = !isMask && layers.contains { BlendNames.name(UInt16($0.blend)) != nil }
            let layerClips = layers.map(\.clip)
            let firstClip = layerClips.first
            let sharedBox = firstClip.flatMap { $0 != CssLayerClip.text.rawValue ? boxes.box($0) : nil }
            let clipDecision = LayersClipDecision.decide(
                isMask: isMask,
                layerClips: layerClips,
                anyBlend: anyBlend,
                sharedClipMatchesContainerBounds: sharedBox?.rect == container.bounds,
                sharedClipRadii: sharedBox?.radii ?? [],
                width: g.width,
                height: g.height
            )

            let clippedAtContainer: Bool
            switch clipDecision {
            case .containerRect:
                container.mask = nil
                container.cornerRadius = 0
                container.masksToBounds = true
                clippedAtContainer = true
            case .containerRoundedRect(let radius, let cornerBits):
                container.mask = nil
                container.cornerRadius = radius
                container.maskedCorners = Self.caCornerMask(cornerBits)
                container.cornerCurve = boxes.continuous ? .continuous : .circular
                container.masksToBounds = true
                clippedAtContainer = true
            case .containerMask(let clip):
                let mask = CAShapeLayer()
                mask.path = boxes.path(clip)
                mask.frame = container.bounds
                container.cornerRadius = 0
                container.masksToBounds = false
                container.mask = mask
                clippedAtContainer = true
            case .perLayer:
                container.mask = nil
                container.cornerRadius = 0
                container.masksToBounds = false
                clippedAtContainer = false
            }

            var hosts: [CALayer] = []
            for (index, layer) in layers.enumerated().reversed() {
                let host = CALayer()
                host.name = "css.layer"
                host.frame = container.bounds
                let filter: String? = isMask
                    ? (index == layers.count - 1 ? nil : BlendNames.composite(layer.composite))
                    : BlendNames.name(UInt16(layer.blend))
                if !clippedAtContainer {
                    if layer.clip == CssLayerClip.text.rawValue && !isMask {
                        // `background-clip: text` needs the glyphs of the text as a mask, which isn't
                        // drawn yet: the layer draws nothing, as off a text.
                        guard let glyphs else {
                            report("background-clip: text draws nothing here", diagnose)
                            continue
                        }
                        host.mask = glyphs()
                    } else {
                        let box = boxes.box(layer.clip)
                        // A rectangle needs no mask: the host clips its bounds there.
                        if box.radii.allSatisfy(\.isZero) {
                            host.frame = box.rect
                            host.masksToBounds = true
                        } else if !isMask && filter == nil,
                                  let uniform = LayersClipDecision.uniformNonZeroCornerClip(
                                      radii: box.radii,
                                      width: Double(box.rect.width),
                                      height: Double(box.rect.height)) {
                            host.frame = box.rect
                            host.cornerRadius = uniform.radius
                            host.maskedCorners = Self.caCornerMask(uniform.cornerBits)
                            host.cornerCurve = boxes.continuous ? .continuous : .circular
                            host.masksToBounds = true
                        } else {
                            let mask = CAShapeLayer()
                            mask.path = boxes.path(layer.clip)
                            mask.frame = host.bounds
                            host.mask = mask
                        }
                    }
                }
                let tiles = CALayer()
                // The tiles keep the border box's coordinates whatever the host's frame.
                tiles.frame = CGRect(x: -host.frame.minX, y: -host.frame.minY, width: g.width, height: g.height)
                host.addSublayer(tiles)
                let area = layer.clip == CssLayerClip.text.rawValue ? container.bounds : boxes.box(layer.clip).rect
                if let tile = makeTile(layer, traits: traits, scale: scale, view: view, diagnose: diagnose) {
                    place(tile, layer, over: area, in: tiles, diagnose: diagnose)
                }
                host.compositingFilter = filter
                hosts.append(host)
            }
            container.sublayers = hosts
        }

        private func report(_ what: String, _ diagnose: (String) -> Void) {
            if reported.insert(what).inserted { diagnose(what) }
        }

        /// The first tile of a layer, at its frame in the border box.
        private func makeTile(_ layer: Layer, traits: UITraitCollection, scale: CGFloat, view: UIView?, diagnose: (String) -> Void) -> CALayer? {
            let t = layer.tile
            let frame = CGRect(x: CGFloat(t.x), y: CGFloat(t.y), width: CGFloat(t.width), height: CGFloat(t.height))
            guard frame.width > 0, frame.height > 0 else { return nil }
            let luminance = isMask && layer.mode == CssMaskMode.luminance.rawValue
            let tile: CALayer
            if case .image(let index) = layer.image {
                // An image of the stylesheet's table, drawn at the tile's size (its luminance for `mask-mode:
                // luminance`); nothing until it is loaded, then the view's layers are drawn again.
                guard let cg = CssPaint.Images.tile(Int(index), size: frame.size, scale: scale, luminance: luminance, for: view) else {
                    waitsForImage = true
                    return nil
                }
                tile = CALayer()
                tile.contents = cg
                tile.contentsGravity = .resize
                tile.contentsScale = scale
            } else {
                tile = GradientTile.make(layer, size: frame.size, traits: traits, luminance: luminance)
                // A repeating gradient's tile holds its bands: each at the screen's scale.
                var scaled = [tile]
                while let l = scaled.popLast() {
                    l.contentsScale = scale
                    scaled.append(contentsOf: l.sublayers ?? [])
                }
            }
            tile.frame = frame
            return tile
        }

        /// Repeats `tile` along each axis that repeats, over `area`: the first instance where the
        /// tiles start to cover the area, a replicator per axis.
        private func place(_ tile: CALayer, _ layer: Layer, over area: CGRect, in parent: CALayer, diagnose: (String) -> Void) {
            let f = tile.frame
            func instances(_ origin: CGFloat, _ size: CGFloat, _ spacing: CGFloat, _ lo: CGFloat, _ hi: CGFloat, repeats: Bool) -> (first: Int, count: Int) {
                let step = size + max(spacing, 0)
                guard repeats, step > 0 else { return (0, 1) }
                let first = Int(((lo - origin - size) / step).rounded(.down)) + 1
                let last = Int(((hi - origin) / step).rounded(.up)) - 1
                return (first, max(last - first + 1, 1))
            }
            let sx = CGFloat(layer.spacingX), sy = CGFloat(layer.spacingY)
            var x = instances(f.minX, f.width, sx, area.minX, area.maxX, repeats: layer.repeatX == CssLayerRepeat.repeat.rawValue)
            var y = instances(f.minY, f.height, sy, area.minY, area.maxY, repeats: layer.repeatY == CssLayerRepeat.repeat.rawValue)
            if x.count * y.count > Self.tileLimit {
                report("a layer of \(x.count * y.count) tiles is drawn with its first \(Self.tileLimit)", diagnose)
                x.count = min(x.count, Self.tileLimit)
                y.count = max(min(y.count, Self.tileLimit / x.count), 1)
            }
            tile.frame = f.offsetBy(dx: CGFloat(x.first) * (f.width + sx), dy: CGFloat(y.first) * (f.height + sy))
            var top: CALayer = tile
            if x.count > 1 {
                let r = CAReplicatorLayer()
                r.frame = parent.bounds
                r.instanceCount = x.count
                r.instanceTransform = CATransform3DMakeTranslation(f.width + sx, 0, 0)
                r.addSublayer(top)
                top = r
            }
            if y.count > 1 {
                let r = CAReplicatorLayer()
                r.frame = parent.bounds
                r.instanceCount = y.count
                r.instanceTransform = CATransform3DMakeTranslation(0, f.height + sy, 0)
                r.addSublayer(top)
                top = r
            }
            parent.addSublayer(top)
        }
    }
}
