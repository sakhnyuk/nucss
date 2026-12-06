// CSS Transforms 1 and 2 on Core Animation: each function as CSS defines its matrix, composed in
// CSS's order, around the view's `transform-origin`; the `perspective` of a parent on its children.
// A view turned in 3D is drawn flat in its parent's plane, as CSS draws it without
// `transform-style: preserve-3d` (`Transforms3D.flattened`).
// Core Animation multiplies row vectors and CSS column vectors: a function's CSS matrix is its
// `CATransform3D` with the same numbers in reading order, and CSS's `f1 f2` — `f1(f2(p))` — is
// `CATransform3DConcat(f2, f1)`.
//
// The view's layer keeps its anchor at the center, so placement by
// bounds and center never moves (NitroUI places views by `bounds` and `center` too, HybridView /
// HybridLabel `setFrame`). Not drawn: `transform-style: preserve-3d` (it needs a
// `CATransformLayer` view between the box and its children, which NitroUI's child management has
// no place for), the individual transforms' sub-key paths
// (`IndividualTransforms.swift`, only for animations) and motion drivers.

internal import UIKit

extension CssPaint {
    enum Transforms {
        /// The S6 `Transform` (tag 7) as an affine transform about the view's center.
        static func affine(_ v: StyleValue) -> CGAffineTransform {
            guard case .transform(let fns) = v else { return .identity }
            var t = CGAffineTransform.identity
            for f in fns.reversed() {
                let g: CGAffineTransform = switch f.kind {
                case .translate: CGAffineTransform(translationX: CGFloat(f.a), y: CGFloat(f.b))
                case .scale: CGAffineTransform(scaleX: CGFloat(f.a), y: CGFloat(f.b))
                case .rotate: CGAffineTransform(rotationAngle: CGFloat(f.a) * .pi / 180)
                }
                t = t.concatenating(g)
            }
            return t
        }
    }

    enum Transforms3D {
        /// One function of a `Transform3` value: its op code and its arguments; `nil` for an
        /// unknown op or a wrong count.
        static func function(op: UInt8, _ a: [Float]) -> CATransform3D? {
            func d(_ i: Int) -> CGFloat { CGFloat(a[i]) }
            func rad(_ deg: CGFloat) -> CGFloat { deg * .pi / 180 }
            switch op {
            case 0 where a.count == 3: // translate(x, y, z)
                return CATransform3DMakeTranslation(d(0), d(1), d(2))
            case 1 where a.count == 3: // scale(x, y, z)
                return CATransform3DMakeScale(d(0), d(1), d(2))
            case 2 where a.count == 4: // rotate3d(x, y, z, angle): no rotation about a zero axis
                let (x, y, z) = (d(0), d(1), d(2))
                guard x != 0 || y != 0 || z != 0 else { return CATransform3DIdentity }
                return CATransform3DMakeRotation(rad(d(3)), x, y, z)
            case 3 where a.count == 2: // skew(x, y)
                var m = CATransform3DIdentity
                m.m12 = tan(rad(d(1)))
                m.m21 = tan(rad(d(0)))
                return m
            case 4 where a.count == 1: // perspective(d); 0 is `none`
                var m = CATransform3DIdentity
                if d(0) > 0 { m.m34 = -1 / d(0) }
                return m
            case 5 where a.count == 6: // matrix(a, b, c, d, e, f)
                var m = CATransform3DIdentity
                m.m11 = d(0); m.m12 = d(1); m.m21 = d(2); m.m22 = d(3); m.m41 = d(4); m.m42 = d(5)
                return m
            case 6 where a.count == 16: // matrix3d, column-major as CSS writes it
                return CATransform3D(
                    m11: d(0), m12: d(1), m13: d(2), m14: d(3),
                    m21: d(4), m22: d(5), m23: d(6), m24: d(7),
                    m31: d(8), m32: d(9), m33: d(10), m34: d(11),
                    m41: d(12), m42: d(13), m43: d(14), m44: d(15))
            default:
                return nil
            }
        }

        /// CSS's composition of functions in the order they are written: `f1 f2 f3` is `f1(f2(f3(p)))`.
        static func compose(_ fns: [CATransform3D]) -> CATransform3D {
            fns.reversed().reduce(CATransform3DIdentity) { CATransform3DConcat($0, $1) }
        }

        /// `m` around `origin` (pt from the frame's top left, with its `z`) of a view of `size`, as
        /// a transform of its layer, whose anchor is its center.
        static func around(_ m: CATransform3D, origin: (x: CGFloat, y: CGFloat, z: CGFloat), size: CGSize) -> CATransform3D {
            let dx = origin.x - size.width / 2, dy = origin.y - size.height / 2, dz = origin.z
            guard dx != 0 || dy != 0 || dz != 0 else { return m }
            let to = CATransform3DMakeTranslation(-dx, -dy, -dz), back = CATransform3DMakeTranslation(dx, dy, dz)
            return CATransform3DConcat(CATransform3DConcat(to, m), back)
        }

        /// A parent's `perspective` (pt; `nil` is `none`) at `origin` (pt from its top left, `nil`
        /// the center) for its children: the layer's `sublayerTransform`.
        static func perspective(_ distance: CGFloat?, origin: CGPoint?, size: CGSize) -> CATransform3D {
            guard let distance, distance > 0 else { return CATransform3DIdentity }
            var p = CATransform3DIdentity
            p.m34 = -1 / distance
            let o = origin ?? CGPoint(x: size.width / 2, y: size.height / 2)
            return around(p, origin: (o.x, o.y, 0), size: size)
        }

        /// A `transform` value as one matrix: `Transform3` (tag 17) by CSS's matrices, the S6
        /// `Transform` (tag 7) by its affine; anything else is the identity.
        static func matrix(_ v: StyleValue) -> CATransform3D {
            switch v {
            case .transform3(let fns):
                compose(fns.compactMap { function(op: $0.op.rawValue, $0.args) })
            case .transform:
                CATransform3DMakeAffineTransform(Transforms.affine(v))
            default:
                CATransform3DIdentity
            }
        }

        /// Whether `m` is an affine transform of the plane (no z, no perspective).
        static func isAffine(_ m: CATransform3D) -> Bool {
            m.m13 == 0 && m.m14 == 0 && m.m23 == 0 && m.m24 == 0 && m.m31 == 0 && m.m32 == 0
                && m.m33 == 1 && m.m34 == 0 && m.m43 == 0 && m.m44 == 1
        }

        /// `m` drawn flat in the parent's plane. Without `transform-style: preserve-3d` an element
        /// turned in 3D is flattened into its parent's plane (CSS Transforms 2, 3D rendering
        /// contexts): siblings paint in their order and never cut through each other. Core
        /// Animation instead sorts sibling layers by the depth their matrices give them, so a card
        /// tilted toward the viewer would show through the card after it. Flat, x, y and the
        /// perspective divide are `m`'s and every point lies at z = 0. A layer's own content is at
        /// z = 0 (Core Animation flattens a layer's sublayers into it), so it looks the same. `m33`
        /// stays 1, so the matrix inverts and a press lands where the layer is drawn. Chromium's
        /// `gfx::Transform::FlattenTo2d` is the same matrix.
        static func flattened(_ m: CATransform3D) -> CATransform3D {
            var f = m
            f.m13 = 0; f.m23 = 0; f.m43 = 0 // nothing of x, y or w reaches z
            f.m31 = 0; f.m32 = 0; f.m34 = 0 // z reaches nothing but z
            f.m33 = 1
            return f
        }

        /// The last factor of a matrix composed in the render server from factors
        /// (`KeyframeTransforms.swift`), where `flattened` can't be applied to the product: the
        /// parent's perspective (`parent`), then z dropped. It doesn't invert; only the
        /// presentation layer holds it, and presses use the model layer's flattened matrix.
        static func flatFactor(parent: CATransform3D?) -> CATransform3D {
            var z = CATransform3DIdentity
            z.m33 = 0
            return CATransform3DConcat(parent ?? CATransform3DIdentity, z)
        }
    }

    /// The transform styles a view holds and the matrices Core Animation draws them with. An
    /// origin away from the center is folded into the matrix.
    struct ViewTransform: Equatable {
        var transform: StyleValue = .null
        var translate: StyleValue = .null
        var rotate: StyleValue = .null
        var scale: StyleValue = .null
        /// `transform-origin`: x, y, z in pt from the frame's top left; empty is the center.
        var origin: [Float] = []
        /// `perspective` of the view on its children, pt; `nil` is `none`.
        var perspective: CGFloat?
        /// `perspective-origin`: x, y in pt from the frame's top left; empty is the center.
        var perspectiveOrigin: [Float] = []

        /// The styles of the view's own matrix (not its children's perspective).
        static let own: Set<UInt16> = [SID.transform, SID.translate, SID.rotate, SID.scale, SID.transformOrigin]

        /// These styles with `style` at `value` (a transition's explicit start).
        func with(_ style: UInt16, _ value: StyleValue) -> ViewTransform {
            var t = self
            _ = t.set(style, value)
            return t
        }

        /// The value of one of the styles, as it was set (`null`: not set).
        func value(of style: UInt16) -> StyleValue {
            switch style {
            case SID.transform: transform
            case SID.translate: translate
            case SID.rotate: rotate
            case SID.scale: scale
            case SID.transformOrigin: origin.isEmpty ? .null : .numbers(origin)
            case SID.perspective: perspective.map { .number(Float($0)) } ?? .null
            case SID.perspectiveOrigin: perspectiveOrigin.isEmpty ? .null : .numbers(perspectiveOrigin)
            default: .null
            }
        }

        /// Stores a style; `false` if `style` is not one of them.
        mutating func set(_ style: UInt16, _ value: StyleValue) -> Bool {
            switch style {
            case SID.transform: transform = value
            case SID.translate: translate = value
            case SID.rotate: rotate = value
            case SID.scale: scale = value
            case SID.transformOrigin: origin = Self.numbers(value)
            case SID.perspective:
                if case .number(let n) = value, n > 0 { perspective = CGFloat(n) } else { perspective = nil }
            case SID.perspectiveOrigin: perspectiveOrigin = Self.numbers(value)
            default: return false
            }
            return true
        }

        private static func numbers(_ v: StyleValue) -> [Float] {
            if case .numbers(let n) = v { n } else { [] }
        }

        /// Whether the matrices depend on the view's size (an origin away from the center).
        var dependsOnSize: Bool { !origin.isEmpty || !perspectiveOrigin.isEmpty }

        var isIdentity: Bool {
            transform == .null && translate == .null && rotate == .null && scale == .null
        }

        /// Nothing of it is set: the view's own transforms are shown.
        var isEmpty: Bool { isIdentity && perspective == nil && origin.isEmpty && perspectiveOrigin.isEmpty }

        /// The view's transformation matrix (CSS Transforms 2 §6): `translate · rotate · scale ·
        /// transform`, around the origin, for a view of `size` whose layer is anchored at its center.
        func matrix(size: CGSize) -> CATransform3D {
            if isIdentity { return CATransform3DIdentity }
            let m = Transforms3D.compose([translate, rotate, scale, transform].map(Transforms3D.matrix))
            let o = origin
            let at: (x: CGFloat, y: CGFloat, z: CGFloat) = o.count >= 2
                ? (CGFloat(o[0]), CGFloat(o[1]), o.count >= 3 ? CGFloat(o[2]) : 0)
                : (size.width / 2, size.height / 2, 0)
            return Transforms3D.around(m, origin: at, size: size)
        }

        /// The matrix the view's layer is drawn with: `matrix(size:)`, then `parent` (the
        /// perspective the parent gives the view, `ViewPaint.parentPerspective`), flattened into
        /// the parent's plane (`Transforms3D.flattened`). A transform of the plane stays as it is.
        func drawn(size: CGSize, parent: CATransform3D?) -> CATransform3D {
            let m = matrix(size: size)
            if Transforms3D.isAffine(m) { return m }
            return Transforms3D.flattened(parent.map { CATransform3DConcat(m, $0) } ?? m)
        }

        /// Whether the view's matrix is an affine transform of the plane: nothing of it depends on
        /// a parent's perspective or on where the view is.
        func isAffine(size: CGSize) -> Bool { Transforms3D.isAffine(matrix(size: size)) }

        /// The perspective the view gives its children (its layer's `sublayerTransform`).
        func sublayer(size: CGSize) -> CATransform3D {
            let p = perspectiveOrigin
            return Transforms3D.perspective(perspective, origin: p.count >= 2 ? CGPoint(x: CGFloat(p[0]), y: CGFloat(p[1])) : nil, size: size)
        }
    }
}
