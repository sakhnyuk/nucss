// The individual transform properties as Core Animation's sub-key paths. CSS draws a view's
// matrix as `translate · rotate · scale · transform`; Core Animation, asked to animate
// `transform.translation.x`, `transform.rotation.z` or `transform.scale.x`, takes the other
// components from the model's matrix and composes them in the same order. So while the view's
// matrix is made of those three alone — no `transform`, an origin at the center, a rotation about
// z — each component animates as a number: a turn of 360° turns, a translation keeps its straight
// line under a rotation, and springs keep each axis's velocity.
//
// A translation along z is left to the matrix, which is drawn flat (`Transforms3D.flattened`): Core
// Animation's `transform.translation.z` would give the layer a depth among its siblings.

internal import UIKit

extension CssPaint {
    enum IndividualTransforms {
        static let translate = ["transform.translation.x", "transform.translation.y", "transform.translation.z"]
        static let rotate = ["transform.rotation.z"]
        static let scale = ["transform.scale.x", "transform.scale.y", "transform.scale.z"]

        /// The sub-key paths of an individual transform style; `nil` for another style.
        static func keys(_ style: UInt16) -> [String]? {
            switch style {
            case SID.translate: translate
            case SID.rotate: rotate
            case SID.scale: scale
            default: nil
            }
        }

        /// Every sub-key path, for removing them.
        static let all = translate + rotate + scale

        /// Whether `t` on `view` is drawn by the three individual properties alone, so their
        /// sub-key paths animate it as CSS does.
        @MainActor
        static func eligible(_ t: ViewTransform, view: UIView) -> Bool {
            guard t.transform == .null || t.transform == .transform3([]) else { return false }
            if t.origin.count >= 2 {
                let size = view.bounds.size
                let z = t.origin.count >= 3 ? t.origin[2] : 0
                if CGFloat(t.origin[0]) != size.width / 2 || CGFloat(t.origin[1]) != size.height / 2 || z != 0 { return false }
            }
            return components(t) != nil
        }

        /// The value of each sub-key path for `t`; `nil` when one of the properties isn't a single
        /// function of its kind, a translation moves along z, or a rotation isn't about the z axis.
        static func components(_ t: ViewTransform) -> [String: Double]? {
            var out: [String: Double] = [:]
            guard let tr = single(t.translate, .translate, identity: [0, 0, 0]), tr[2] == 0,
                  let sc = single(t.scale, .scale, identity: [1, 1, 1]),
                  let ro = single(t.rotate, .rotate, identity: [0, 0, 1, 0]) else { return nil }
            for (k, v) in zip(translate, tr) { out[k] = Double(v) }
            for (k, v) in zip(scale, sc) { out[k] = Double(v) }
            // rotate3d(x, y, z, deg) about the z axis only (a zero angle about any axis is none).
            if ro[3] == 0 {
                out[rotate[0]] = 0
            } else {
                guard ro[0] == 0, ro[1] == 0, ro[2] != 0 else { return nil }
                out[rotate[0]] = Double(ro[3]) * .pi / 180 * (ro[2] < 0 ? -1 : 1)
            }
            return out
        }

        private static func single(_ v: StyleValue, _ op: CssTransform3Op, identity: [Float]) -> [Float]? {
            switch v {
            case .null, .transform3([]): identity
            case .transform3(let fns) where fns.count == 1 && fns[0].op == op && fns[0].args.count == identity.count: fns[0].args
            default: nil
            }
        }
    }
}
