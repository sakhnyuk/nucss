// The types live in the `CssPaint` namespace (`CornerCurve` would clash with NitroUI's).
//
// The paths of a CSS box (CSS Backgrounds 3 §4, §5): its outer and inner edges with
// their corners, and the region each border side fills. Every path has the same elements
// whatever the radii and the border widths — a corner is always one cubic Bézier (`round`) or
// three (`squircle`), also a square one, whose points then sit at the corner — because a radius
// transition draws the box at every frame (`BoxStyle`), and Core Animation goes from one frame's
// path to the next only between paths of the same elements.

internal import CoreGraphics
internal import Foundation

extension CssPaint {
    /// One cubic Bézier segment: its two control points and its end.
    struct Cubic: Equatable {
        var c1: CGPoint
        var c2: CGPoint
        var to: CGPoint
    }

    /// A corner of an outline, clockwise: from its start on the edge before it to its end on the
    /// edge after it.
    struct CornerCurve: Equatable {
        var start: CGPoint
        var segments: [Cubic]
        var end: CGPoint { segments.last?.to ?? start }

        /// The point at `u` (0…1 over the whole corner).
        func point(_ u: Double) -> CGPoint {
            let n = segments.count
            guard n > 0 else { return start }
            let x = min(max(u, 0), 1) * Double(n)
            let i = min(Int(x), n - 1)
            let t = CGFloat(x - Double(i))
            let p0 = i == 0 ? start : segments[i - 1].to
            let s = segments[i]
            let mt = 1 - t
            let a = mt * mt * mt, b = 3 * mt * mt * t, c = 3 * mt * t * t, d = t * t * t
            return CGPoint(x: a * p0.x + b * s.c1.x + c * s.c2.x + d * s.to.x,
                           y: a * p0.y + b * s.c1.y + c * s.c2.y + d * s.to.y)
        }

        /// The corner cut at `u` into the part before and the part after, each with as many segments
        /// as the corner: the segment `u` falls in is split (de Casteljau), and each part is padded
        /// with segments that stay at the cut.
        func split(at u: Double) -> (before: CornerCurve, after: CornerCurve) {
            let n = segments.count
            guard n > 0 else { return (self, self) }
            let x = min(max(u, 0), 1) * Double(n)
            let i = min(Int(x), n - 1)
            let t = CGFloat(x - Double(i))
            let p0 = i == 0 ? start : segments[i - 1].to
            let s = segments[i]
            func mix(_ a: CGPoint, _ b: CGPoint) -> CGPoint { CGPoint(x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t) }
            let ab = mix(p0, s.c1), bc = mix(s.c1, s.c2), cd = mix(s.c2, s.to)
            let abc = mix(ab, bc), bcd = mix(bc, cd)
            let m = mix(abc, bcd)
            let stay = Cubic(c1: m, c2: m, to: m)
            let before = Array(segments[..<i]) + [Cubic(c1: ab, c2: abc, to: m)] + Array(repeating: stay, count: n - i - 1)
            let after = Array(repeating: stay, count: i) + [Cubic(c1: bcd, c2: cd, to: s.to)] + Array(segments[(i + 1)...])
            return (CornerCurve(start: start, segments: before), CornerCurve(start: m, segments: after))
        }

        /// The same corner run the other way.
        var reversed: CornerCurve {
            var segs: [Cubic] = []
            let points = [start] + segments.map(\.to)
            for k in stride(from: segments.count - 1, through: 0, by: -1) {
                segs.append(Cubic(c1: segments[k].c2, c2: segments[k].c1, to: points[k]))
            }
            return CornerCurve(start: end, segments: segs)
        }
    }

    enum BoxPaths {
        /// The corners of a rectangle with radii `r` (top-left, top-right, bottom-right, bottom-left),
        /// in that order, each clockwise.
        static func corners(x: Double, y: Double, width w: Double, height h: Double, radii r: [CornerRadius],
                            continuous: Bool) -> [CornerCurve] {
            continuous ? continuousCorners(x: x, y: y, width: w, height: h, radii: r) : roundCorners(x: x, y: y, width: w, height: h, radii: r)
        }

        /// A quarter ellipse per corner as one cubic: the control points 4/3 (√2 − 1) of a radius from
        /// the ends; a square corner is one cubic at the corner point.
        private static func roundCorners(x: Double, y: Double, width w: Double, height h: Double, radii r: [CornerRadius]) -> [CornerCurve] {
            let k = 0.5522847498307936
            func pt(_ px: Double, _ py: Double) -> CGPoint { CGPoint(x: px, y: py) }
            let tl = r[0], tr = r[1], br = r[2], bl = r[3]
            return [
                CornerCurve(start: pt(x, y + tl.y), segments: [Cubic(c1: pt(x, y + tl.y - k * tl.y), c2: pt(x + tl.x - k * tl.x, y), to: pt(x + tl.x, y))]),
                CornerCurve(start: pt(x + w - tr.x, y), segments: [Cubic(c1: pt(x + w - tr.x + k * tr.x, y), c2: pt(x + w, y + tr.y - k * tr.y), to: pt(x + w, y + tr.y))]),
                CornerCurve(start: pt(x + w, y + h - br.y), segments: [Cubic(c1: pt(x + w, y + h - br.y + k * br.y), c2: pt(x + w - br.x + k * br.x, y + h), to: pt(x + w - br.x, y + h))]),
                CornerCurve(start: pt(x + bl.x, y + h), segments: [Cubic(c1: pt(x + bl.x - k * bl.x, y + h), c2: pt(x, y + h - bl.y + k * bl.y), to: pt(x, y + h - bl.y))]),
            ]
        }

        /// `corner-shape: squircle`: each rounded corner is the continuous corner of
        /// `cornerCurve = .continuous` — UIKit's own Bézier, which leaves each edge 1.529 radii from the
        /// corner. With less room than that, the radius stays and the smoothing shrinks (corner
        /// smoothing as Figma describes it, "Desperately seeking squircles"); stretched per axis for
        /// elliptical radii. Three cubics per corner; a square one is three at the corner point.
        private static func continuousCorners(x: Double, y: Double, width w: Double, height h: Double, radii r: [CornerRadius]) -> [CornerCurve] {
            // The corner point, the direction the path comes in along, the one it leaves along, its radii.
            typealias Corner = (px: Double, py: Double, ux: Double, uy: Double, vx: Double, vy: Double, r: CornerRadius)
            let corners: [Corner] = [
                (x, y, 0, -1, 1, 0, r[0]),          // top-left
                (x + w, y, 1, 0, 0, 1, r[1]),       // top-right
                (x + w, y + h, 0, 1, -1, 0, r[2]),  // bottom-right
                (x, y + h, -1, 0, 0, -1, r[3]),     // bottom-left
            ]
            /// A point `back` radii back along the incoming edge and `out` radii along the outgoing one.
            func pt(_ c: Corner, _ back: Double, _ out: Double) -> CGPoint {
                let b = (c.ux != 0 ? c.r.x : c.r.y) * back, o = (c.vx != 0 ? c.r.x : c.r.y) * out
                return CGPoint(x: c.px - c.ux * b + c.vx * o, y: c.py - c.uy * b + c.vy * o)
            }
            /// The corner's smoothing: iOS's, less when the box has no room for it.
            func smoothing(_ c: Corner) -> Double {
                max(0, min(0.52866483, (w / 2) / max(c.r.x, 0.001) - 1, (h / 2) / max(c.r.y, 0.001) - 1))
            }
            /// The corner in unit radii, from the incoming edge to the outgoing one (`back`, `out`).
            func segments(_ s: Double) -> [[(Double, Double)]] {
                let deg = Double.pi / 180
                let total = 1 + s
                let arcMeasure = 90 * (1 - s)
                let arcLength = sin(arcMeasure / 2 * deg) * sqrt(2)
                let alpha = (90 - arcMeasure) / 2
                let p34 = tan(alpha / 2 * deg)
                let beta = 45 * s
                let cc = p34 * cos(beta * deg)
                let dd = cc * tan(beta * deg)
                let bb = (total - arcLength - cc - dd) / 3
                let aa = 2 * bb
                let p0 = (total - aa - bb - cc, dd), p3 = (dd, total - aa - bb - cc)
                // The arc around (1, 1), radius 1, as one cubic: tangents at its ends, 4/3 tan(θ/4).
                let theta = arcMeasure * deg
                let k = 4.0 / 3.0 * tan(theta / 4)
                func tangent(_ q: (Double, Double)) -> (Double, Double) {
                    var t = (-(q.1 - 1), q.0 - 1)
                    if t.0 * (p3.0 - p0.0) + t.1 * (p3.1 - p0.1) < 0 { t = (-t.0, -t.1) }
                    return t
                }
                let t0 = tangent(p0), t3 = tangent(p3)
                return [[(total - aa, 0), (total - aa - bb, 0), p0],
                        [(p0.0 + k * t0.0, p0.1 + k * t0.1), (p3.0 - k * t3.0, p3.1 - k * t3.1), p3],
                        [(0, total - aa - bb), (0, total - aa), (0, total)]]
            }
            return corners.map { c in
                if c.r.isZero {
                    let at = CGPoint(x: c.px, y: c.py)
                    return CornerCurve(start: at, segments: Array(repeating: Cubic(c1: at, c2: at, to: at), count: 3))
                }
                let s = smoothing(c)
                // With room for it: the continuous corner of UIKit itself (its Bézier, as measured).
                let curves: [[(Double, Double)]] = s >= 0.52866483 - 1e-6 ? [
                    [(1.08849323, 0), (0.86840689, 0), (0.63149399, 0.07491100)],
                    [(0.37282392, 0.16330300), (0.16330300, 0.37282392), (0.07491100, 0.63149399)],
                    [(0, 0.86840689), (0, 1.08849323), (0, 1.52866483)],
                ] : segments(s)
                return CornerCurve(start: pt(c, 1 + s, 0),
                                   segments: curves.map { Cubic(c1: pt(c, $0[0].0, $0[0].1), c2: pt(c, $0[1].0, $0[1].1), to: pt(c, $0[2].0, $0[2].1)) })
            }
        }

        /// A rectangle with its corners, clockwise from the top-left corner's end on the top edge.
        static func rect(x: Double, y: Double, width w: Double, height h: Double, radii r: [CornerRadius], continuous: Bool) -> CGPath {
            let p = CGMutablePath()
            guard w > 0, h > 0 else { return p }
            let c = corners(x: x, y: y, width: w, height: h, radii: r, continuous: continuous)
            p.move(to: c[0].end)
            for k in [1, 2, 3, 0] {
                p.addLine(to: c[k].start)
                add(c[k], to: p)
            }
            p.closeSubpath()
            return p
        }

        private static func add(_ c: CornerCurve, to p: CGMutablePath) {
            for s in c.segments { p.addCurve(to: s.to, control1: s.c1, control2: s.c2) }
        }

        /// The outer edge of a box.
        static func outer(_ g: BoxGeometry, continuous: Bool) -> CGPath {
            rect(x: 0, y: 0, width: g.width, height: g.height, radii: g.radii, continuous: continuous)
        }

        /// The inner edge of its border (the padding edge).
        static func inner(_ g: BoxGeometry, continuous: Bool) -> CGPath {
            let i = g.inner
            return rect(x: i.x, y: i.y, width: i.width, height: i.height, radii: g.innerRadii, continuous: continuous)
        }

        /// The whole border: the outer edge and the inner one (filled even-odd).
        static func ring(_ g: BoxGeometry, continuous: Bool) -> CGPath {
            let p = CGMutablePath()
            p.addPath(outer(g, continuous: continuous))
            p.addPath(inner(g, continuous: continuous))
            return p
        }

        /// The region the border sides `sides` fill, one closed outline per side. Neighbouring sides
        /// meet along the line from the outer corner of the box to the inner corner of the padding box
        /// (CSS draws the join there); each corner's curve, outer and inner, is cut where that line
        /// crosses it. No boolean operation: the elements are the same whatever the radii.
        static func sides(_ g: BoxGeometry, _ sides: [BoxGeometry.Side], continuous: Bool) -> CGPath {
            let p = CGMutablePath()
            guard g.width > 0, g.height > 0 else { return p }
            let i = g.inner
            let outerCorners = corners(x: 0, y: 0, width: g.width, height: g.height, radii: g.radii, continuous: continuous)
            let innerCorners = corners(x: i.x, y: i.y, width: i.width, height: i.height, radii: g.innerRadii, continuous: continuous)
            let o = [CGPoint(x: 0, y: 0), CGPoint(x: g.width, y: 0), CGPoint(x: g.width, y: g.height), CGPoint(x: 0, y: g.height)]
            let n = [CGPoint(x: i.x, y: i.y), CGPoint(x: i.x + i.width, y: i.y),
                     CGPoint(x: i.x + i.width, y: i.y + i.height), CGPoint(x: i.x, y: i.y + i.height)]
            // Each corner, outer and inner, cut at the join of its two sides.
            let cuts = (0..<4).map { k -> (outer: (before: CornerCurve, after: CornerCurve), inner: (before: CornerCurve, after: CornerCurve)) in
                (outerCorners[k].split(at: crossing(outerCorners[k], from: o[k], to: n[k])),
                 innerCorners[k].split(at: crossing(innerCorners[k], from: o[k], to: n[k])))
            }
            for side in sides {
                // Side k runs from corner k to corner k+1 (top: top-left → top-right), clockwise.
                let a = cuts[side.rawValue], b = cuts[(side.rawValue + 1) % 4]
                p.move(to: a.outer.after.start)
                add(a.outer.after, to: p)
                p.addLine(to: b.outer.before.start)
                add(b.outer.before, to: p)
                p.addLine(to: b.inner.before.end)
                add(b.inner.before.reversed, to: p)
                p.addLine(to: a.inner.after.end)
                add(a.inner.after.reversed, to: p)
                p.closeSubpath()
            }
            return p
        }

        /// Where along `c` (0…1) the line through `a` and `b` crosses it: the corner's curve runs from
        /// one side of the line to the other. A line the curve stays on one side of — a side without
        /// a border gives its whole corner to the other — cuts it at the end nearer the line.
        static func crossing(_ c: CornerCurve, from a: CGPoint, to b: CGPoint) -> Double {
            let dx = b.x - a.x, dy = b.y - a.y
            func f(_ u: Double) -> CGFloat {
                let q = c.point(u)
                return dx * (q.y - a.y) - dy * (q.x - a.x)
            }
            let f0 = f(0), f1 = f(1)
            if f0 == 0 { return 0 }
            if f1 == 0 { return 1 }
            if (f0 > 0) == (f1 > 0) { return abs(f0) <= abs(f1) ? 0 : 1 }
            var lo = 0.0, hi = 1.0
            for _ in 0..<40 {
                let mid = (lo + hi) / 2
                if (f(mid) > 0) == (f0 > 0) { lo = mid } else { hi = mid }
            }
            return (lo + hi) / 2
        }
    }
}
