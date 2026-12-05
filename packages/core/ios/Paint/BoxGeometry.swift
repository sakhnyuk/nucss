// The geometry of a CSS box's border and corners (CSS Backgrounds 3 §5 "Rounded Corners",
// §4 "Borders"), for hosts that draw borders per side and radii per corner themselves.
// Platform-independent; points, origin at the top-left corner of the border box.

extension CssPaint {
    /// A corner's radii: `x` along the horizontal edge, `y` along the vertical one. Equal for a
    /// circular corner; a used percentage of a rectangle gives an elliptical one.
    struct CornerRadius: Equatable {
        var x: Double
        var y: Double

        init(_ x: Double, _ y: Double) {
            self.x = max(x, 0)
            self.y = max(y, 0)
        }

        init(_ r: Double) {
            self.init(r, r)
        }

        static let zero = CornerRadius(0)

        var isZero: Bool { x == 0 || y == 0 }
    }

    struct BoxGeometry: Equatable {
        /// Sides in CSS order.
        enum Side: Int, CaseIterable { case top, right, bottom, left }
        /// Corners in CSS order.
        enum Corner: Int, CaseIterable { case topLeft, topRight, bottomRight, bottomLeft }

        var width: Double
        var height: Double
        /// Border widths: top, right, bottom, left.
        var widths: [Double]
        /// The radii of the outer border edge as drawn: top-left, top-right, bottom-right,
        /// bottom-left, scaled down where they don't fit (§5.5).
        private(set) var radii: [CornerRadius]

        init(width: Double, height: Double, widths: [Double] = [0, 0, 0, 0], radii: [CornerRadius] = Array(repeating: .zero, count: 4)) {
            self.width = max(width, 0)
            self.height = max(height, 0)
            self.widths = (0..<4).map { max(widths.indices.contains($0) ? widths[$0] : 0, 0) }
            let r = (0..<4).map { radii.indices.contains($0) ? radii[$0] : .zero }
            self.radii = Self.fit(r, width: self.width, height: self.height)
        }

        /// CSS Backgrounds 3 §5.5: if the radii on a side add up to more than the side, every radius
        /// is scaled by the smallest such ratio. A corner with one zero radius is square.
        static func fit(_ r: [CornerRadius], width: Double, height: Double) -> [CornerRadius] {
            let r = r.map { $0.isZero ? CornerRadius.zero : $0 }
            let sums: [(length: Double, sum: Double)] = [
                (width, r[0].x + r[1].x), (height, r[1].y + r[2].y),
                (width, r[3].x + r[2].x), (height, r[0].y + r[3].y),
            ]
            let f = sums.reduce(1.0) { f, s in s.sum > 0 ? min(f, s.length / s.sum) : f }
            return f < 1 ? r.map { CornerRadius($0.x * f, $0.y * f) } : r
        }

        /// One width, one radius, circular corners: what a platform's single layer border draws.
        var isUniform: Bool {
            Set(widths).count == 1 && Set(radii.map(\.x)).count == 1 && radii.allSatisfy { $0.x == $0.y }
        }

        /// The radii of the inner border edge (the padding edge): each outer radius less the
        /// adjacent border width, per axis, never below 0 (§5.2).
        var innerRadii: [CornerRadius] {
            let (t, r, b, l) = (widths[0], widths[1], widths[2], widths[3])
            return [
                CornerRadius(radii[0].x - l, radii[0].y - t),
                CornerRadius(radii[1].x - r, radii[1].y - t),
                CornerRadius(radii[2].x - r, radii[2].y - b),
                CornerRadius(radii[3].x - l, radii[3].y - b),
            ].map { $0.isZero ? .zero : $0 }
        }

        /// The padding box: the border box less the border widths (empty when they meet).
        var inner: (x: Double, y: Double, width: Double, height: Double) {
            let x = min(widths[3], width), y = min(widths[0], height)
            return (x, y, max(width - widths[1] - x, 0), max(height - widths[2] - y, 0))
        }
    }
}
