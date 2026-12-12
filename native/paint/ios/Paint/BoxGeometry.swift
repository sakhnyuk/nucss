// The geometry of a CSS box's border and corners (CSS Backgrounds 3 §5 "Rounded Corners",
// §4 "Borders"), for hosts that draw borders per side and radii per corner themselves.
// Platform-independent; points, origin at the top-left corner of the border box.

internal import CoreGraphics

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
            if widths.count == 4 && widths[0] >= 0 && widths[1] >= 0 && widths[2] >= 0 && widths[3] >= 0 {
                self.widths = widths
            } else {
                self.widths = (0..<4).map { max(widths.indices.contains($0) ? widths[$0] : 0, 0) }
            }
            if radii.count == 4 {
                self.radii = Self.fit(radii, width: self.width, height: self.height)
            } else {
                let r = (0..<4).map { radii.indices.contains($0) ? radii[$0] : .zero }
                self.radii = Self.fit(r, width: self.width, height: self.height)
            }
        }

        /// CSS Backgrounds 3 §5.5: if the radii on a side add up to more than the side, every radius
        /// is scaled by the smallest such ratio. A corner with one zero radius is square.
        static func fit(_ r: [CornerRadius], width: Double, height: Double) -> [CornerRadius] {
            let r0 = r[0].isZero ? CornerRadius.zero : r[0]
            let r1 = r[1].isZero ? CornerRadius.zero : r[1]
            let r2 = r[2].isZero ? CornerRadius.zero : r[2]
            let r3 = r[3].isZero ? CornerRadius.zero : r[3]
            var f = 1.0
            let s0 = r0.x + r1.x
            if s0 > 0 { f = min(f, width / s0) }
            let s1 = r1.y + r2.y
            if s1 > 0 { f = min(f, height / s1) }
            let s2 = r3.x + r2.x
            if s2 > 0 { f = min(f, width / s2) }
            let s3 = r0.y + r3.y
            if s3 > 0 { f = min(f, height / s3) }
            if f < 1 {
                return [
                    CornerRadius(r0.x * f, r0.y * f),
                    CornerRadius(r1.x * f, r1.y * f),
                    CornerRadius(r2.x * f, r2.y * f),
                    CornerRadius(r3.x * f, r3.y * f),
                ]
            }
            if r.count == 4 && r0 == r[0] && r1 == r[1] && r2 == r[2] && r3 == r[3] {
                return r
            }
            return [r0, r1, r2, r3]
        }

        /// Zero-allocation scalar equivalent of `BoxGeometry(width:height:radii:).radii.map(\.x).max()`,
        /// preserving exact CSS Backgrounds 3 §5.5 scaling across all `maskedCorners` subsets.
        static func fittedUniformRadius(_ r: [CornerRadius], width: Double, height: Double) -> CGFloat {
            let w = max(width, 0)
            let h = max(height, 0)
            let r0 = r.count > 0 && !r[0].isZero ? r[0] : .zero
            let r1 = r.count > 1 && !r[1].isZero ? r[1] : .zero
            let r2 = r.count > 2 && !r[2].isZero ? r[2] : .zero
            let r3 = r.count > 3 && !r[3].isZero ? r[3] : .zero
            var f = 1.0
            let s0 = r0.x + r1.x
            if s0 > 0 { f = min(f, w / s0) }
            let s1 = r1.y + r2.y
            if s1 > 0 { f = min(f, h / s1) }
            let s2 = r3.x + r2.x
            if s2 > 0 { f = min(f, w / s2) }
            let s3 = r0.y + r3.y
            if s3 > 0 { f = min(f, h / s3) }
            let mx = max(max(r0.x, r1.x), max(r2.x, r3.x))
            return CGFloat(f < 1 ? mx * f : mx)
        }

        /// One width, one radius, circular corners: what a platform's single layer border draws.
        var isUniform: Bool {
            let w0 = widths[0]
            if widths[1] != w0 || widths[2] != w0 || widths[3] != w0 { return false }
            let r0 = radii[0]
            if r0.x != r0.y { return false }
            for i in 1..<4 {
                if radii[i].x != r0.x || radii[i].y != r0.x { return false }
            }
            return true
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

    /// Clip strategy for `LayersPainter`: either a single clip on the shared `container` layer
    /// (avoiding N per-layer `CAShapeLayer` masks) or per-layer clipping on each `host` layer.
    enum LayersClipDecision: Equatable {
        /// Clip each layer on its own `host` (required for masks, blended layers that must blend
        /// against `background-color` below `container`, `background-clip: text`, or mixed clip boxes).
        case perLayer
        /// Hardware rectangle clip (`masksToBounds = true`, `cornerRadius = 0`) on `container`.
        case containerRect
        /// Hardware rounded-rectangle clip (`cornerRadius + maskedCorners + masksToBounds`) on `container`.
        /// `cornerBits` uses bit 0..3 = top-left, top-right, bottom-right, bottom-left.
        case containerRoundedRect(radius: CGFloat, cornerBits: UInt8)
        /// Single `CAShapeLayer` path mask on `container` for shared inset or non-uniform radii.
        case containerMask(clip: UInt8)

        /// Returns `(fittedRadius, cornerBits)` when every non-zero corner in `radii` shares the same
        /// circular radius (`r.x == r.y`), or `nil` for all-zero, elliptical, or mixed radii.
        static func uniformNonZeroCornerClip(
            radii: [CornerRadius],
            width: Double,
            height: Double
        ) -> (radius: CGFloat, cornerBits: UInt8)? {
            guard width > 0, height > 0 else { return nil }
            var first: CornerRadius?
            var bits: UInt8 = 0
            for (i, r) in radii.enumerated() where i < 4 {
                if r.isZero { continue }
                if r.x != r.y { return nil }
                if let f = first {
                    if r != f { return nil }
                } else {
                    first = r
                }
                bits |= UInt8(1 << i)
            }
            guard first != nil else { return nil }
            let fitted = BoxGeometry.fittedUniformRadius(radii, width: width, height: height)
            return (fitted, bits)
        }

        /// Decides whether `LayersPainter` can apply a single clip on `container` or must fall back
        /// to per-layer clipping.
        static func decide(
            isMask: Bool,
            layerClips: [UInt8],
            anyBlend: Bool,
            sharedClipMatchesContainerBounds: Bool,
            sharedClipRadii: [CornerRadius],
            width: Double,
            height: Double
        ) -> LayersClipDecision {
            guard !isMask, !anyBlend, let firstClip = layerClips.first else {
                return .perLayer
            }
            guard firstClip != CssLayerClip.text.rawValue,
                  layerClips.allSatisfy({ $0 == firstClip }) else {
                return .perLayer
            }
            if sharedClipMatchesContainerBounds {
                if sharedClipRadii.allSatisfy(\.isZero) {
                    return .containerRect
                }
                if let uniform = uniformNonZeroCornerClip(radii: sharedClipRadii, width: width, height: height) {
                    return .containerRoundedRect(radius: uniform.radius, cornerBits: uniform.cornerBits)
                }
            }
            return .containerMask(clip: firstClip)
        }
    }
}
