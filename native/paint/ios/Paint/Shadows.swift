// `box-shadow` on UIKit: a layer per shadow with a `shadowPath`, the first shadow on top. An outer
// shadow is drawn outside the border edge and masked off the box (CSS never shows it under the
// view); an `inset` one inside the padding edge, above the background. Both follow the corners'
// radii, grown or shrunk by `spread`.
//
// With the transition of a shadow list (padding shadows, animations from the presentation layer) and the
// shape targets of a radius transition; the transition's timing is the engine's `TransitionSpec`.

internal import UIKit

extension CssPaint {
    @MainActor
    final class ShadowPainter {
        /// The outer shadows, at the bottom of the view's layer.
        private let outerLayer = CALayer()
        /// The inset shadows, above the box's background (and the painter's layers).
        private let innerLayer = CALayer()
        /// The shadows drawn.
        private var shadows: [Shadow] = []
        /// Each shadow's layer, by its index in `shadows`.
        private var layers: [CALayer] = []
        /// The shadows drawn transparent: the padding of the shorter list of a transition.
        private var padding: Set<Int> = []
        private var continuous = false

        /// The paths that follow the box's shape: each shadow's `shadowPath` and the masks, with
        /// their paths for a geometry, as `update` draws them.
        func shapeTargets() -> [ShapeTarget] {
            let continuous = self.continuous
            var out: [ShapeTarget] = []
            for (l, s) in zip(layers, shadows) {
                out.append(ShapeTarget(layer: l, key: "shadowPath") { Self.path($0, s, continuous: continuous) })
            }
            let outs = shadows.filter { !$0.inset }
            if let m = outerLayer.mask, !outs.isEmpty {
                let reach = Self.reach(outs)
                out.append(ShapeTarget(layer: m, key: "path") { Self.outerMask($0, reach: reach, continuous: continuous) })
            }
            if let m = innerLayer.mask, shadows.contains(where: \.inset) {
                out.append(ShapeTarget(layer: m, key: "path") { BoxPaths.inner($0, continuous: continuous) })
            }
            return out
        }

        /// What a shadow layer shows, read from the screen for a transition's start.
        private struct Look {
            var offset: CGSize
            var radius: CGFloat
            var color: CGColor?
            var path: CGPath?
        }

        /// Stops the transitions of the shadows: their model values show.
        func stopTransitions() {
            for l in layers {
                for key in ["shadowOffset", "shadowRadius", "shadowColor", "shadowPath"] { l.removeAnimation(forKey: "css.\(key)") }
            }
        }

        init() {
            outerLayer.name = "css.box.shadows"
            innerLayer.name = "css.box.inset-shadows"
        }

        /// The containers while they are in the view's layer.
        var outer: CALayer? { outerLayer.superlayer != nil ? outerLayer : nil }
        var inner: CALayer? { innerLayer.superlayer != nil ? innerLayer : nil }

        /// Each shadow's layer, by its index in the list drawn.
        var shadowLayers: [CALayer] { layers }
        /// The masks of the outer and of the inset shadows, while there are some.
        var outerMask: CALayer? { outerLayer.superlayer != nil ? outerLayer.mask : nil }
        var innerMask: CALayer? { innerLayer.superlayer != nil ? innerLayer.mask : nil }

        /// A shadow's `shadowPath`: the box grown by its spread (outer), or the frame around its hole.
        static func path(_ g: BoxGeometry, _ s: Shadow, continuous: Bool) -> CGPath {
            s.inset ? insetPath(g, s, continuous: continuous) : spread(g, by: CGFloat(s.spread), x: 0, y: 0, continuous: continuous)
        }

        /// How far outside the box the outer shadows reach.
        static func reach(_ outs: [Shadow]) -> CGFloat {
            outs.map { CGFloat(abs($0.x) + abs($0.y) + 2 * max($0.blur, 0) + abs($0.spread)) }.max() ?? 0
        }

        /// Off the box: a ring from far outside to the outer edge (filled even-odd).
        static func outerMask(_ g: BoxGeometry, reach: CGFloat, continuous: Bool) -> CGPath {
            let m = CGMutablePath()
            m.addRect(CGRect(x: 0, y: 0, width: g.width, height: g.height).insetBy(dx: -reach - 8, dy: -reach - 8))
            m.addPath(BoxPaths.outer(g, continuous: continuous))
            return m
        }

        /// An inset shadow's path: a frame around the padding box, shrunk by the spread and moved
        /// by the offset. A shadow path fills by the non-zero rule: the hole, clockwise inside a
        /// rectangle drawn the other way round, is cut out.
        static func insetPath(_ g: BoxGeometry, _ s: Shadow, continuous: Bool) -> CGPath {
            let hole = inner(g, shrunkBy: CGFloat(s.spread), x: CGFloat(s.x), y: CGFloat(s.y), continuous: continuous)
            let reach = CGFloat(abs(s.x) + abs(s.y) + 2 * max(s.blur, 0) + abs(s.spread)) + 8
            let r = CGRect(x: 0, y: 0, width: g.width, height: g.height).insetBy(dx: -reach, dy: -reach)
            let ring = CGMutablePath()
            ring.move(to: CGPoint(x: r.minX, y: r.minY))
            ring.addLine(to: CGPoint(x: r.minX, y: r.maxY))
            ring.addLine(to: CGPoint(x: r.maxX, y: r.maxY))
            ring.addLine(to: CGPoint(x: r.maxX, y: r.minY))
            ring.closeSubpath()
            ring.addPath(hole)
            return ring
        }

        /// Draws `shadows` for the box `g` of `view`, a layer each. With `transition`, each
        /// shadow animates from the one on screen at its index to its new value: the shorter list
        /// is padded with transparent shadows of zero lengths and the other's `inset` (CSS
        /// Backgrounds 3 §6.1.1); a pair that differs in `inset` snaps.
        /// `transparent`: the shadows of `new` that are drawn transparent (the slots of key frames
        /// the box itself has no shadow for); `reach`: how far the key frames' outer shadows go.
        func update(_ view: UIView, geometry g: BoxGeometry, shadows new: [Shadow], boxLayers: Int, continuous: Bool = false,
                    transition: TransitionSpec? = nil, transparent: Set<Int> = [], reach keyframeReach: CGFloat = 0) {
            self.continuous = continuous
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            defer { CATransaction.commit() }
            let bounds = CGRect(x: 0, y: 0, width: g.width, height: g.height)
            let old = shadows
            var list = new
            var pad: Set<Int> = transparent
            var from: [Look] = []
            if transition != nil {
                from = zip(layers, old).map { l, _ in
                    let p = l.presentation() ?? l
                    return Look(offset: p.shadowOffset, radius: p.shadowRadius, color: p.shadowColor, path: p.shadowPath)
                }
                for i in list.count..<max(old.count, list.count) {
                    list.append(Shadow(x: 0, y: 0, blur: 0, spread: 0, inset: old[i].inset, color: old[i].color))
                    pad.insert(i)
                }
                for i in old.count..<list.count {
                    let s = list[i]
                    let zero = Shadow(x: 0, y: 0, blur: 0, spread: 0, inset: s.inset, color: s.color)
                    from.append(Look(offset: .zero, radius: 0, color: Self.color(s, transparent: true, view.traitCollection),
                                     path: Self.path(g, zero, continuous: continuous)))
                }
            }
            shadows = list
            padding = pad
            let outs = list.indices.filter { !list[$0].inset }, ins = list.indices.filter { list[$0].inset }
            // Outer: under everything; first on top.
            let outLayers = fill(outerLayer, count: outs.count)
            let inLayers = fill(innerLayer, count: ins.count)
            var byIndex = [CALayer](repeating: CALayer(), count: list.count)
            for (k, i) in outs.reversed().enumerated() { byIndex[i] = outLayers[k] }
            for (k, i) in ins.reversed().enumerated() { byIndex[i] = inLayers[k] }
            layers = byIndex
            for (i, s) in list.enumerated() {
                let l = byIndex[i]
                l.frame = bounds
                l.shadowPath = Self.path(g, s, continuous: continuous)
                l.shadowOffset = s.inset ? .zero : CGSize(width: CGFloat(s.x), height: CGFloat(s.y))
                // CSS's blur radius is twice the deviation; Core Animation's radius is the deviation.
                l.shadowRadius = CGFloat(max(s.blur, 0)) / 2
                l.shadowOpacity = 1
                l.shadowColor = Self.color(s, transparent: pad.contains(i), view.traitCollection)
            }
            if outs.isEmpty {
                outerLayer.removeFromSuperlayer()
            } else {
                let mask = (outerLayer.mask as? CAShapeLayer) ?? CAShapeLayer()
                // During a transition the mask leaves room for both ends.
                // And, under key frames, for the farthest of their shadows.
                let reach = max(Self.reach(outs.map { list[$0] }), Self.reach(old.filter { !$0.inset }), keyframeReach)
                mask.path = Self.outerMask(g, reach: reach, continuous: continuous)
                mask.fillRule = .evenOdd
                outerLayer.mask = mask
                outerLayer.frame = bounds
                if view.layer.sublayers?.first !== outerLayer { view.layer.insertSublayer(outerLayer, at: 0) }
            }
            // Inset: a frame around the padding box, its shadow falling inward.
            if ins.isEmpty {
                innerLayer.removeFromSuperlayer()
            } else {
                let mask = (innerLayer.mask as? CAShapeLayer) ?? CAShapeLayer()
                mask.path = BoxPaths.inner(g, continuous: continuous)
                innerLayer.mask = mask
                innerLayer.frame = bounds
                let index = (outs.isEmpty ? 0 : 1) + boxLayers
                if view.layer.sublayers?.firstIndex(of: innerLayer) != index {
                    innerLayer.removeFromSuperlayer()
                    view.layer.insertSublayer(innerLayer, at: UInt32(index))
                }
            }
            guard let t = transition else { return }
            for (i, s) in list.enumerated() {
                let wasInset = i < old.count ? old[i].inset : s.inset
                guard wasInset == s.inset, i < from.count else { continue }
                let l = byIndex[i], f = from[i]
                animate(l, "shadowOffset", NSValue(cgSize: f.offset), NSValue(cgSize: l.shadowOffset), t)
                animate(l, "shadowRadius", f.radius, l.shadowRadius, t)
                animate(l, "shadowColor", f.color, l.shadowColor, t)
                animate(l, "shadowPath", f.path, l.shadowPath, t)
            }
        }

        private func animate(_ layer: CALayer, _ key: String, _ from: Any?, _ to: Any?, _ t: TransitionSpec) {
            guard let from, !TransitionRunner.same(from, to) else { return }
            layer.add(TransitionRunner.animation(key: key, from: from, to: to, t, layer: layer, scalar: nil), forKey: "css.\(key)")
        }

        /// A shadow's color for the traits; a padding shadow is its color made transparent, so the
        /// transition fades it as CSS's premultiplied interpolation does.
        private static func color(_ s: Shadow, transparent: Bool = false, _ traits: UITraitCollection) -> CGColor {
            let c = (ColorRoles.color(s.color) ?? .black).resolvedColor(with: traits)
            return transparent ? c.withAlphaComponent(0).cgColor : c.cgColor
        }

        /// Colors again for the view's traits (a theme switch).
        func resolveColors(_ view: UIView) {
            for (i, (l, s)) in zip(layers, shadows).enumerated() {
                l.shadowColor = Self.color(s, transparent: padding.contains(i), view.traitCollection)
            }
        }

        func remove() {
            outerLayer.removeFromSuperlayer()
            innerLayer.removeFromSuperlayer()
            shadows = []
            padding = []
            layers = []
        }

        /// The container's shadow layers: the ones there are keep their place; a different count
        /// replaces them. Bottom first.
        private func fill(_ container: CALayer, count: Int) -> [CALayer] {
            if let old = container.sublayers, old.count == count { return old }
            let made = (0..<count).map { _ in CALayer() }
            container.sublayers = made.isEmpty ? nil : made
            return made
        }

        /// The outer edge grown by `spread` (shrunk when negative): the radii grow with it, a
        /// square corner stays square (CSS Backgrounds 3 §7.1.1, simplified).
        static func spread(_ g: BoxGeometry, by s: CGFloat, x: CGFloat, y: CGFloat, continuous: Bool = false) -> CGPath {
            let w = max(g.width + 2 * Double(s), 0), h = max(g.height + 2 * Double(s), 0)
            let radii = g.radii.map { $0.isZero ? CornerRadius.zero : CornerRadius(max($0.x + Double(s), 0), max($0.y + Double(s), 0)) }
            return BoxPaths.rect(x: Double(x - s), y: Double(y - s), width: w, height: h, radii: radii, continuous: continuous)
        }

        /// The padding edge shrunk by `spread` and offset: the hole an inset shadow falls into.
        static func inner(_ g: BoxGeometry, shrunkBy s: CGFloat, x: CGFloat, y: CGFloat, continuous: Bool = false) -> CGPath {
            let i = g.inner
            let w = max(i.width - 2 * Double(s), 0), h = max(i.height - 2 * Double(s), 0)
            let radii = g.innerRadii.map { $0.isZero ? CornerRadius.zero : CornerRadius(max($0.x - Double(s), 0), max($0.y - Double(s), 0)) }
            return BoxPaths.rect(x: i.x + Double(s + x), y: i.y + Double(s + y), width: w, height: h, radii: radii, continuous: continuous)
        }
    }
}
