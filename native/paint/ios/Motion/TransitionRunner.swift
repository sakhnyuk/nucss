// CSS transitions on UIKit: explicit Core Animation animations, one per (layer, key path), keyed
// so a new change replaces the running one, from the value on screen (the presentation layer) to
// the value the paint batch set. Which style transitions, for how long and along which curve is
// the engine's decision (a `Transition` record before the batch); this adds the animations once
// the batch's model values are final (after the box drew its borders and corners).
//
// Every easing plays in the render server: a cubic one as a `CABasicAnimation`, `steps()` and
// `linear()` as key frames computed once, a spring as a `CASpringAnimation` with the start
// velocity the engine hands over. The individual transforms animate their own sub-key paths
// (`IndividualTransforms`). Once added, nothing of this runs per frame.
//
// - The transitions of a batch come with it, per change (`TransitionSpec`).
// - A spring's stiffness, damping, settle time and start velocity arrive computed (Rust:
//   crates/css-motion), so `ScalarMotion` keeps only the value on screen of a sub-key path.
// - No enter / exit runs, no `transition-end` reports, no timelines bound to a key path: the
//   engine times events; `@starting-style` comes as a `from` value.

internal import UIKit

extension CssPaint {
    /// The transitions of one paint batch of one view: what is on screen is noted before the
    /// batch changes the model (`willChange`), the animations are added after it (`run`).
    @MainActor
    struct TransitionRun {
        private struct Pending {
            let style: UInt16
            let spec: TransitionSpec
            /// The layers that animate, each with its key path and its on-screen value before the
            /// change.
            var layers: [(layer: CALayer, key: String, from: Any?)]
            /// An individual transform: the view's transform styles before the change, and the
            /// value on screen of each sub-key path then.
            var transform: (before: ViewTransform, screen: [String: Double])?
        }

        private var pending: [Pending] = []
        let view: UIView
        let paint: ViewPaint

        init(view: UIView, paint: ViewPaint) {
            self.view = view
            self.paint = paint
        }

        var isEmpty: Bool { pending.isEmpty }

        /// Notes a change of `style` about to be applied: call before the model changes.
        mutating func willChange(_ style: UInt16, _ spec: TransitionSpec) {
            guard TransitionRunner.keyPath(style) != nil else {
                // What the box draws itself (radii, shadows) and a text's color note their own
                // state.
                paint.willTransition(style, spec, view: view)
                return
            }
            // Several longhands share one layer property (four border colors): the first change
            // of the batch keeps the value on screen.
            let targets = TransitionRunner.targets(style, view: view, paint: paint)
            let fresh = targets.filter { t in
                !pending.contains { p in p.layers.contains { $0.layer === t.0 && $0.key == t.1 } }
            }
            var p = Pending(style: style, spec: spec,
                            layers: fresh.map { t in (t.0, t.1, spec.from.flatMap { TransitionRunner.layerValue($0, style: style, view: view, paint: paint, layer: t.0) }
                                                       ?? TransitionRunner.onScreen(t.0, t.1)) })
            if let keys = IndividualTransforms.keys(style), !pending.contains(where: { $0.style == style }) {
                let model = paint.transformStyles
                var screen = TransitionRunner.componentsOnScreen(view.layer, keys, model: model)
                if let from = spec.from, let start = IndividualTransforms.components(model.with(style, from)) {
                    for k in keys { screen[k] = start[k] }
                }
                p.transform = (model, screen)
            } else if fresh.isEmpty {
                return
            }
            pending.append(p)
        }

        /// Adds the animations of the changes noted, now that the model values are final.
        func run() {
            for p in pending {
                let after = paint.transformStyles
                if let tr = p.transform, IndividualTransforms.eligible(after, view: view),
                   let to = IndividualTransforms.components(after), let keys = IndividualTransforms.keys(p.style) {
                    // The matrix animates by its components.
                    let layer = view.layer
                    if layer.animation(forKey: "css.transform") != nil { layer.removeAnimation(forKey: "css.transform") }
                    for (i, key) in keys.enumerated() {
                        guard let from = tr.screen[key], let target = to[key],
                              from != target || ScalarMotion.running(on: layer, key: key) != nil else { continue }
                        // The engine's speeds are in CSS units per second: degrees for a rotation.
                        var velocity = i < p.spec.velocity.count ? Double(p.spec.velocity[i]) : 0
                        if p.style == SID.rotate { velocity *= .pi / 180 }
                        TransitionRunner.animateScalar(layer, key: key, from: from, to: target, p.spec, velocity: velocity)
                    }
                    continue
                }
                if IndividualTransforms.keys(p.style) != nil || ViewTransform.own.contains(p.style) {
                    TransitionRunner.stopComponents(view.layer)
                }
                for (layer, key, from) in p.layers where TransitionRunner.attached(layer, to: view) {
                    let to = layer.value(forKeyPath: key)
                    let velocity = p.style == SID.opacity ? p.spec.velocity.first.map(Double.init) ?? 0 : 0
                    TransitionRunner.animate(layer, key: key, from: from, to: to, p.spec, velocity: velocity)
                }
            }
        }
    }

    @MainActor
    enum TransitionRunner {
        /// The layer key path that animates `style`; `nil` for what the box draws itself, a
        /// text's color, and what doesn't animate.
        static func keyPath(_ style: UInt16) -> String? {
            switch style {
            case SID.opacity: "opacity"
            // The longhands of the view's matrix animate it as one `CATransform3D`, which Core
            // Animation interpolates by decomposing it, where they can't animate their own
            // sub-key paths (an author's `transform` too: CSS interpolates its function lists).
            case SID.transform, SID.translate, SID.rotate, SID.scale, SID.transformOrigin: "transform"
            // The perspective on the children: the view's `sublayerTransform`, and the matrices of
            // the children turned in 3D, which hold it (`ViewPaint.parentPerspective`).
            case SID.perspective, SID.perspectiveOrigin: "sublayerTransform"
            case SID.backgroundColor: "backgroundColor"
            case SID.outlineColor: "fillColor"
            case _ where SID.borderColor.contains(style): "borderColor"
            default: nil
            }
        }

        /// The layers a transition of `style` animates, with their key paths: the view's own
        /// layer while it draws the box, the box painter's layers otherwise.
        static func targets(_ style: UInt16, view: UIView, paint: ViewPaint) -> [(CALayer, String)] {
            guard let key = keyPath(style) else { return [] }
            if style == SID.backgroundColor || style == SID.outlineColor || SID.borderColor.contains(style) {
                return paint.box?.animatedLayers(style, view: view) ?? (style == SID.outlineColor ? [] : [(view.layer, key)])
            }
            if style == SID.perspective || style == SID.perspectiveOrigin {
                return [(view.layer, key)] + paint.turnedChildren(view).map { ($0.layer, "transform") }
            }
            return [(view.layer, key)]
        }

        /// The value on screen now: the presentation layer's, else the model's.
        static func onScreen(_ layer: CALayer, _ keyPath: String) -> Any? {
            (layer.presentation() ?? layer).value(forKeyPath: keyPath)
        }

        /// Still drawn for `view` (a box that switched between its layer and the painter snaps).
        static func attached(_ layer: CALayer, to view: UIView) -> Bool {
            var m = view.layer.mask
            while let x = m {
                if x === layer { return true }
                m = x.mask
            }
            var l: CALayer? = layer
            while let x = l {
                if x === view.layer { return true }
                l = x.superlayer
            }
            return false
        }

        /// The value on screen of each sub-key path: a running animation of it, else the model's
        /// component (unwrapped: a turn is 2π, not 0), else what the presentation layer decomposes
        /// to while a whole-matrix animation runs.
        static func componentsOnScreen(_ layer: CALayer, _ keys: [String], model: ViewTransform) -> [String: Double] {
            let components = IndividualTransforms.components(model)
            let matrixRuns = layer.animation(forKey: "css.transform") != nil
            var out: [String: Double] = [:]
            let now = CACurrentMediaTime()
            for k in keys {
                if let m = ScalarMotion.running(on: layer, key: k) {
                    out[k] = m.value(at: now)
                } else if !matrixRuns, let c = components?[k] {
                    out[k] = c
                } else if let v = onScreen(layer, k) as? NSNumber {
                    out[k] = v.doubleValue
                }
            }
            return out
        }

        /// Removes the animations of the individual transforms' sub-key paths: the whole matrix
        /// animates instead.
        static func stopComponents(_ layer: CALayer) {
            for key in IndividualTransforms.all where layer.animation(forKey: "css.\(key)") != nil {
                layer.removeAnimation(forKey: "css.\(key)")
                ScalarMotion.clear(on: layer, key: key)
            }
        }

        /// Stops the transition of `style` on `view`: the model value shows.
        static func cancel(_ style: UInt16, view: UIView, paint: ViewPaint) {
            if let keys = IndividualTransforms.keys(style) {
                for key in keys {
                    view.layer.removeAnimation(forKey: "css.\(key)")
                    ScalarMotion.clear(on: view.layer, key: key)
                }
            }
            for (layer, key) in targets(style, view: view, paint: paint) {
                layer.removeAnimation(forKey: "css.\(key)")
                ScalarMotion.clear(on: layer, key: key)
            }
            paint.cancelTransition(style, view: view)
        }

        /// A style value as its layer property holds it (an explicit start: `@starting-style`); for
        /// `perspective` on a child's `layer` (`targets`), that child's matrix.
        static func layerValue(_ v: StyleValue, style: UInt16, view: UIView, paint: ViewPaint, layer: CALayer? = nil) -> Any? {
            if style == SID.perspective || style == SID.perspectiveOrigin, let layer, layer !== view.layer {
                guard let child = layer.delegate as? UIView, let p = ViewPaint.existing(child) else { return nil }
                return NSValue(caTransform3D: p.drawnMatrix(p.transformStyles, view: child, parent: paint.transformStyles.with(style, v)))
            }
            switch style {
            case SID.opacity:
                if case .number(let n) = v { return Float(min(max(n, 0), 1)) }
                return Float(1)
            case _ where ViewTransform.own.contains(style):
                return NSValue(caTransform3D: paint.drawnMatrix(paint.transformStyles.with(style, v), view: view))
            case SID.perspective, SID.perspectiveOrigin:
                return NSValue(caTransform3D: paint.transformStyles.with(style, v).sublayer(size: view.bounds.size))
            case SID.backgroundColor, SID.outlineColor, _ where SID.borderColor.contains(style):
                return (ColorRoles.color(v) ?? .clear).resolvedColor(with: view.traitCollection).cgColor
            default:
                return nil
            }
        }

        // MARK: Core Animation

        /// Animates `key` of `layer` from `from` to `to`, unless they are the same.
        static func animate(_ layer: CALayer, key: String, from: Any?, to: Any?, _ t: TransitionSpec, velocity: Double) {
            var (from, to) = (from, to)
            // No color is a transparent one. CSS interpolates colors premultiplied, so a fade to
            // or from transparent keeps the other end's hue: the transparent end takes it.
            if isColor(from) || isColor(to) {
                let clear = { (other: Any?) -> Any? in (other as! CGColor?)?.copy(alpha: 0) ?? UIColor.clear.cgColor }
                if from == nil || (from as! CGColor).alpha == 0 { from = clear(to) }
                if to == nil || (to as! CGColor).alpha == 0 { to = clear(from) }
            }
            guard let from, !same(from, to) else { return }
            let scalar = number(from).flatMap { f in number(to).map { (f, $0, velocity) } }
            let a = animation(key: key, from: from, to: to, t, layer: layer, scalar: scalar)
            layer.add(a, forKey: "css.\(key)")
            KeyframeRunner.reassert(layer, key: key)
            if let scalar { ScalarMotion.started(on: layer, key: key, from: scalar.0, to: scalar.1, t, velocity: velocity) }
        }

        /// A number animated on a sub-key path, from the value on screen, with the start velocity
        /// of a spring (units per second).
        static func animateScalar(_ layer: CALayer, key: String, from: Double, to: Double, _ t: TransitionSpec, velocity: Double) {
            let a = animation(key: key, from: NSNumber(value: from), to: NSNumber(value: to), t, layer: layer, scalar: (from, to, velocity))
            layer.add(a, forKey: "css.\(key)")
            KeyframeRunner.reassert(layer, key: key)
            ScalarMotion.started(on: layer, key: key, from: from, to: to, t, velocity: velocity)
        }

        /// The animation of `key` from `from` to `to` along the transition's curve: a cubic easing
        /// as a basic animation, `steps()` and `linear()` as key frames computed once, a spring as
        /// a `CASpringAnimation`. `scalar`: the numbers of a number-valued key and the velocity on
        /// screen (units per second).
        static func animation(key: String, from: Any?, to: Any?, _ t: TransitionSpec, layer: CALayer,
                              scalar: (from: Double, to: Double, velocity: Double)?) -> CAAnimation {
            let a: CAAnimation
            let seconds = Double(max(t.duration, 0)) / 1000
            switch t.curve {
            case .spring(let stiffness, let damping, let settle):
                let spring = CASpringAnimation(keyPath: key)
                spring.fromValue = from
                spring.toValue = to
                spring.mass = 1
                spring.stiffness = CGFloat(stiffness)
                spring.damping = CGFloat(damping)
                // Core Animation's start velocity is a share of the distance per second.
                if let scalar, scalar.to != scalar.from { spring.initialVelocity = CGFloat(scalar.velocity / (scalar.to - scalar.from)) }
                spring.duration = Double(max(settle, 0)) / 1000
                a = spring
            case .steps(let n, let position) where Interpolation.mixes(from, to):
                let count = max(n, 1)
                let k = CAKeyframeAnimation(keyPath: key)
                k.calculationMode = .discrete
                // One value per step, held from its boundary to the next; the last key time is 1.
                k.values = (0..<count).map { i in
                    Interpolation.mix(from, to, EasingCurve.steps((Double(i) + 0.5) / Double(count), count: count, position: position)) as Any
                }
                k.keyTimes = (0...count).map { NSNumber(value: Double($0) / Double(count)) }
                k.duration = seconds
                a = k
            case .points(let points) where points.count >= 2 && Interpolation.mixes(from, to):
                let k = CAKeyframeAnimation(keyPath: key)
                k.calculationMode = .linear
                k.values = points.map { Interpolation.mix(from, to, Double($0.output)) as Any }
                k.keyTimes = points.map { NSNumber(value: min(max(Double($0.input), 0), 1)) }
                k.duration = seconds
                a = k
            default:
                let b = CABasicAnimation(keyPath: key)
                b.fromValue = from
                b.toValue = to
                b.duration = seconds
                let (x1, y1, x2, y2): (Float, Float, Float, Float) = if case .cubic(let a, let b, let c, let d) = t.curve { (a, b, c, d) } else { (0.25, 0.1, 0.25, 1) }
                b.timingFunction = CAMediaTimingFunction(controlPoints: x1, y1, x2, y2)
                a = b
            }
            schedule(a, delay: t.delay, layer: layer)
            return a
        }

        /// The delay (also a negative one: it starts partway, as in CSS) and the display's rate.
        static func schedule(_ a: CAAnimation, delay: Float, layer: CALayer) {
            if delay != 0 {
                a.beginTime = layer.convertTime(CACurrentMediaTime(), from: nil) + CFTimeInterval(delay) / 1000
                a.fillMode = .backwards
            }
            let top = Float(max(UIScreen.main.maximumFramesPerSecond, 60))
            a.preferredFrameRateRange = CAFrameRateRange(minimum: min(60, top), maximum: top, preferred: top)
        }

        nonisolated static func number(_ v: Any?) -> Double? {
            switch v {
            case let n as NSNumber: n.doubleValue
            case let f as Float: Double(f)
            case let f as CGFloat: Double(f)
            case let d as Double: d
            default: nil
            }
        }

        nonisolated static func isColor(_ v: Any?) -> Bool {
            guard let v else { return false }
            return CFGetTypeID(v as CFTypeRef) == CGColor.typeID
        }

        nonisolated static func same(_ a: Any?, _ b: Any?) -> Bool {
            switch (a, b) {
            case (let x as Float, let y as Float): x == y
            case (let x as CGFloat, let y as CGFloat): x == y
            case (let x as NSNumber, let y as NSNumber): x == y
            case (let x as NSValue, let y as NSValue): x == y
            case (nil, nil): true
            default:
                if let x = a, let y = b, CFGetTypeID(x as CFTypeRef) == CGPath.typeID, CFGetTypeID(y as CFTypeRef) == CGPath.typeID {
                    (x as! CGPath) == (y as! CGPath)
                } else if let x = a, let y = b, isColor(x), isColor(y) {
                    (x as! CGColor) == (y as! CGColor)
                } else {
                    false
                }
            }
        }
    }

    /// A number-valued transition running on a layer's key path: what it shows at a moment, so
    /// a retarget of a sub-key path starts from there (the presentation layer gives a rotation
    /// back without its turns). Kept on the layer itself while its animation is the one under
    /// the key.
    final class ScalarMotion: NSObject {
        let from: Double
        let to: Double
        /// Media time of its start (after the delay).
        let begin: CFTimeInterval
        let timing: TransitionTiming

        init(from: Double, to: Double, begin: CFTimeInterval, timing: TransitionTiming) {
            self.from = from
            self.to = to
            self.begin = begin
            self.timing = timing
        }

        func value(at now: CFTimeInterval) -> Double {
            from + (to - from) * timing.progress(now - begin)
        }

        private static func slot(_ key: String) -> String { "css.motion.\(key)" }

        /// The record of the transition running on `key`, if its animation is still the layer's.
        @MainActor
        static func running(on layer: CALayer, key: String) -> ScalarMotion? {
            guard let m = layer.value(forKey: slot(key)) as? ScalarMotion, layer.animation(forKey: "css.\(key)") != nil else { return nil }
            return CACurrentMediaTime() - m.begin < m.timing.seconds ? m : nil
        }

        @MainActor
        static func started(on layer: CALayer, key: String, from: Double, to: Double, _ t: TransitionSpec, velocity: Double) {
            let distance = to - from
            let v0 = distance != 0 ? velocity / distance : 0
            let m = ScalarMotion(from: from, to: to, begin: CACurrentMediaTime() + CFTimeInterval(t.delay) / 1000,
                                 timing: TransitionTiming(t, velocity: v0))
            layer.setValue(m, forKey: slot(key))
        }

        @MainActor
        static func clear(on layer: CALayer, key: String) {
            layer.setValue(nil, forKey: slot(key))
        }
    }

    /// Values between two layer values, for key frames Core Animation can't compute from an easing
    /// (`steps()`, `linear()`): numbers, colors, points, sizes, rectangles and matrices component
    /// by component, and paths of the same elements point by point.
    enum Interpolation {
        static func mixes(_ a: Any?, _ b: Any?) -> Bool {
            mix(a, b, 0.5) != nil
        }

        static func mix(_ a: Any?, _ b: Any?, _ p: Double) -> Any? {
            func lerp(_ x: Double, _ y: Double) -> Double { x + (y - x) * p }
            if let x = TransitionRunner.number(a), let y = TransitionRunner.number(b) { return NSNumber(value: lerp(x, y)) }
            guard let a, let b else { return nil }
            let ca = a as CFTypeRef, cb = b as CFTypeRef
            if CFGetTypeID(ca) == CGColor.typeID, CFGetTypeID(cb) == CGColor.typeID {
                let space = CGColorSpace(name: CGColorSpace.extendedSRGB)!
                guard let x = (ca as! CGColor).converted(to: space, intent: .defaultIntent, options: nil)?.components,
                      let y = (cb as! CGColor).converted(to: space, intent: .defaultIntent, options: nil)?.components,
                      x.count == y.count else { return nil }
                return CGColor(colorSpace: space, components: zip(x, y).map { CGFloat(lerp(Double($0), Double($1))) })
            }
            if CFGetTypeID(ca) == CGPath.typeID, CFGetTypeID(cb) == CGPath.typeID {
                return mixPaths(ca as! CGPath, cb as! CGPath, p)
            }
            guard let x = a as? NSValue, let y = b as? NSValue, String(cString: x.objCType) == String(cString: y.objCType) else { return nil }
            let type = String(cString: x.objCType)
            if type.hasPrefix("{CATransform3D") {
                let (m, n) = (x.caTransform3DValue, y.caTransform3DValue)
                func e(_ u: CGFloat, _ v: CGFloat) -> CGFloat { CGFloat(lerp(Double(u), Double(v))) }
                return NSValue(caTransform3D: CATransform3D(
                    m11: e(m.m11, n.m11), m12: e(m.m12, n.m12), m13: e(m.m13, n.m13), m14: e(m.m14, n.m14),
                    m21: e(m.m21, n.m21), m22: e(m.m22, n.m22), m23: e(m.m23, n.m23), m24: e(m.m24, n.m24),
                    m31: e(m.m31, n.m31), m32: e(m.m32, n.m32), m33: e(m.m33, n.m33), m34: e(m.m34, n.m34),
                    m41: e(m.m41, n.m41), m42: e(m.m42, n.m42), m43: e(m.m43, n.m43), m44: e(m.m44, n.m44)))
            }
            if type.hasPrefix("{CGPoint") {
                let (u, v) = (x.cgPointValue, y.cgPointValue)
                return NSValue(cgPoint: CGPoint(x: lerp(u.x, v.x), y: lerp(u.y, v.y)))
            }
            if type.hasPrefix("{CGSize") {
                let (u, v) = (x.cgSizeValue, y.cgSizeValue)
                return NSValue(cgSize: CGSize(width: lerp(u.width, v.width), height: lerp(u.height, v.height)))
            }
            if type.hasPrefix("{CGRect") {
                let (u, v) = (x.cgRectValue, y.cgRectValue)
                return NSValue(cgRect: CGRect(x: lerp(u.minX, v.minX), y: lerp(u.minY, v.minY),
                                              width: lerp(u.width, v.width), height: lerp(u.height, v.height)))
            }
            return nil
        }

        private static func lerp(_ x: CGFloat, _ y: CGFloat, _ p: Double) -> CGFloat {
            x + (y - x) * CGFloat(p)
        }

        /// Two paths of the same elements, point by point; `nil` otherwise.
        static func mixPaths(_ a: CGPath, _ b: CGPath, _ p: Double) -> CGPath? {
            var ea: [(CGPathElementType, [CGPoint])] = []
            var eb: [(CGPathElementType, [CGPoint])] = []
            a.applyWithBlock { e in ea.append((e.pointee.type, points(e.pointee))) }
            b.applyWithBlock { e in eb.append((e.pointee.type, points(e.pointee))) }
            guard ea.count == eb.count, zip(ea, eb).allSatisfy({ $0.0 == $1.0 }) else { return nil }
            let out = CGMutablePath()
            for (x, y) in zip(ea, eb) {
                let pts = zip(x.1, y.1).map { CGPoint(x: lerp($0.x, $1.x, p), y: lerp($0.y, $1.y, p)) }
                switch x.0 {
                case .moveToPoint: out.move(to: pts[0])
                case .addLineToPoint: out.addLine(to: pts[0])
                case .addQuadCurveToPoint: out.addQuadCurve(to: pts[1], control: pts[0])
                case .addCurveToPoint: out.addCurve(to: pts[2], control1: pts[0], control2: pts[1])
                case .closeSubpath: out.closeSubpath()
                @unknown default: return nil
                }
            }
            return out
        }

        private static func points(_ e: CGPathElement) -> [CGPoint] {
            let n = switch e.type {
            case .moveToPoint, .addLineToPoint: 1
            case .addQuadCurveToPoint: 2
            case .addCurveToPoint: 3
            default: 0
            }
            return (0..<n).map { e.points[$0] }
        }
    }
}
