// The geometry and the paths of a CSS box (BoxGeometry.swift, BoxPaths.swift).
//
// The fill checks use `CGPath.contains` instead of a rendered layer, so they need no UIKit. Compiled only with `-D CSS_PAINT_TESTS`.

#if CSS_PAINT_TESTS
import CoreGraphics
import Testing
@testable import NitroCss

private typealias BoxGeometry = CssPaint.BoxGeometry
private typealias CornerRadius = CssPaint.CornerRadius
private typealias BoxPaths = CssPaint.BoxPaths

@Suite struct BoxGeometryTests {
    @Test func radiiThatFitAreKept() {
        let g = BoxGeometry(width: 100, height: 100, radii: [.zero, CornerRadius(12), CornerRadius(24), CornerRadius(48)])
        #expect(g.radii == [.zero, CornerRadius(12), CornerRadius(24), CornerRadius(48)])
        #expect(!g.isUniform)
    }

    @Test func radiiThatDontFitScaleTogether() {
        // CSS: `border-radius: 9999px` of a 100 × 40 box is 20 (the smallest ratio, 40 / 19998).
        let g = BoxGeometry(width: 100, height: 40, radii: Array(repeating: CornerRadius(9999), count: 4))
        for r in g.radii {
            #expect(abs(r.x - 20) < 1e-9 && abs(r.y - 20) < 1e-9)
        }
        #expect(g.isUniform)
        // Two corners of one side: 80 + 80 on a 100 side → × 0.625 everywhere.
        let h = BoxGeometry(width: 100, height: 300, radii: [CornerRadius(80), CornerRadius(80), CornerRadius(10), .zero])
        #expect(h.radii == [CornerRadius(50), CornerRadius(50), CornerRadius(6.25), .zero])
    }

    @Test func aCornerWithOneZeroRadiusIsSquare() {
        let g = BoxGeometry(width: 100, height: 100, radii: [CornerRadius(20, 0), CornerRadius(10), .zero, .zero])
        #expect(g.radii[0] == .zero)
    }

    @Test func ellipticalRadiiOfAPercentage() {
        // `border-radius: 50%` of 100 × 60, as the engine sends it: 50/30 at every corner.
        let g = BoxGeometry(width: 100, height: 60, radii: Array(repeating: CornerRadius(50, 30), count: 4))
        #expect(g.radii.allSatisfy { $0 == CornerRadius(50, 30) })
        #expect(!g.isUniform)
    }

    @Test func innerRadiiLoseTheAdjacentWidths() {
        let g = BoxGeometry(width: 100, height: 100, widths: [1, 4, 8, 12], radii: Array(repeating: CornerRadius(10), count: 4))
        #expect(g.innerRadii == [CornerRadius(0, 0), CornerRadius(6, 9), CornerRadius(6, 2), .zero])
        #expect(g.inner == (12, 1, 84, 91))
    }

    @Test func uniformIsOneWidthAndOneCircularRadius() {
        #expect(BoxGeometry(width: 10, height: 10, widths: [2, 2, 2, 2], radii: Array(repeating: CornerRadius(3), count: 4)).isUniform)
        #expect(!BoxGeometry(width: 10, height: 10, widths: [2, 2, 2, 1]).isUniform)
    }

    @Test func bordersWiderThanTheBoxMeet() {
        let g = BoxGeometry(width: 10, height: 10, widths: [8, 8, 8, 8])
        #expect(g.inner.width == 0 && g.inner.height == 0)
    }

    @Test func fittedUniformRadiusMatchesBoxGeometryFitBitForBitAcrossMaskedCorners() {
        let sizes: [(Double, Double)] = [
            (0, 0), (10, 0), (0, 10), (1, 1), (20, 60), (60, 20), (100, 40), (37.5, 19.25), (300, 300),
        ]
        let radiiValues: [Double] = [0, 4, 8, 12.5, 25, 50, 100, 9999]
        for mask in 0..<16 {
            for rVal in radiiValues {
                let r = CornerRadius(rVal)
                let corners: [CornerRadius] = [
                    (mask & 1) != 0 ? r : .zero,
                    (mask & 2) != 0 ? r : .zero,
                    (mask & 4) != 0 ? r : .zero,
                    (mask & 8) != 0 ? r : .zero,
                ]
                for (w, h) in sizes {
                    let expected = CGFloat(BoxGeometry(width: w, height: h, radii: corners).radii.map(\.x).max() ?? 0)
                    let actual = BoxGeometry.fittedUniformRadius(corners, width: w, height: h)
                    #expect(
                        actual.bitPattern == expected.bitPattern,
                        "mask=\(mask) r=\(rVal) size=(\(w),\(h)): actual=\(actual) expected=\(expected)"
                    )
                }
            }
        }
    }
}

/// The elements of a path: one letter per element (`m`, `l`, `q`, `c`, `z`).
private func elements(_ path: CGPath) -> String {
    var out = ""
    path.applyWithBlock { e in
        switch e.pointee.type {
        case .moveToPoint: out += "m"
        case .addLineToPoint: out += "l"
        case .addQuadCurveToPoint: out += "q"
        case .addCurveToPoint: out += "c"
        case .closeSubpath: out += "z"
        @unknown default: out += "?"
        }
    }
    return out
}

/// Whether the pixel at `(x, y)` (its center) is inside a path filled even-odd, as the painter's
/// border layers fill.
private func filled(_ path: CGPath) -> (Int, Int) -> Bool {
    { x, y in path.contains(CGPoint(x: Double(x) + 0.5, y: Double(y) + 0.5), using: .evenOdd) }
}

@Suite struct BoxPathsTests {
    /// Every corner keeps its elements whatever its radius — a square corner, a round one, a
    /// squircle — and so does every border side, whatever the radii and the widths.
    @Test func aBoxPathHasTheSameElementsWhateverItsRadii() {
        let some = [CornerRadius(4), CornerRadius(28), .zero, CornerRadius(10, 20)]
        let none = Array(repeating: CornerRadius.zero, count: 4)
        for continuous in [false, true] {
            let a = BoxPaths.rect(x: 0, y: 0, width: 100, height: 100, radii: some, continuous: continuous)
            let b = BoxPaths.rect(x: 0, y: 0, width: 100, height: 100, radii: none, continuous: continuous)
            #expect(elements(a) == elements(b), "continuous \(continuous)")
            let g1 = BoxGeometry(width: 100, height: 80, widths: [2, 6, 2, 0], radii: some)
            let g2 = BoxGeometry(width: 100, height: 80, widths: [8, 1, 0, 3], radii: none)
            for sides: [BoxGeometry.Side] in [[.top], [.left, .right], [.top, .right, .bottom]] {
                #expect(elements(BoxPaths.sides(g1, sides, continuous: continuous)) == elements(BoxPaths.sides(g2, sides, continuous: continuous)))
            }
        }
    }

    /// The sides of a border are cut along the line from the box's corner to the padding box's
    /// corner, also through a rounded corner, and together they fill the ring.
    @Test func borderSidesMeetAtTheCornerJoins() {
        let g = BoxGeometry(width: 100, height: 100, widths: [10, 30, 10, 30], radii: Array(repeating: CornerRadius(40), count: 4))
        let top = filled(BoxPaths.sides(g, [.top], continuous: false))
        let right = filled(BoxPaths.sides(g, [.right], continuous: false))
        let rest = filled(BoxPaths.sides(g, [.bottom, .left], continuous: false))
        let ring = filled(BoxPaths.ring(g, continuous: false))
        // The join of the top-right corner runs from (100, 0) to (70, 10): above it the top side,
        // below it the right one.
        #expect(top(60, 3) && !right(60, 3))
        #expect(right(90, 30) && !top(90, 30))
        for (x, y) in [(50, 4), (95, 50), (60, 3), (90, 30), (75, 8), (85, 15)] {
            #expect(ring(x, y) == (top(x, y) || right(x, y) || rest(x, y)), "(\(x), \(y))")
        }
        #expect(!top(50, 50) && !right(50, 50), "the padding box is not the border")
    }

    @Test func aRoundedRectStaysInsideItsCorners() {
        let p = BoxPaths.rect(x: 0, y: 0, width: 100, height: 60, radii: Array(repeating: CornerRadius(20), count: 4), continuous: false)
        #expect(!p.contains(CGPoint(x: 1, y: 1)), "the corner is cut")
        #expect(p.contains(CGPoint(x: 50, y: 1)) && p.contains(CGPoint(x: 1, y: 30)))
        #expect(BoxPaths.rect(x: 0, y: 0, width: 0, height: 10, radii: [], continuous: false).isEmpty)
    }
}
#endif
