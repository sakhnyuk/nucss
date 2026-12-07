// The transform properties of a view animated by several keyframe animations (CSS Transforms 2
// §6): `translate`, `rotate`, `scale` and `transform` are four properties, each from its own
// animation, with its own duration, iterations, direction and fill, composed as
// `translate · rotate · scale · transform` around the origin. One animation's key frames are
// sampled into one matrix (or the sub-key paths) by `KeyframeRunner.add`; across animations of
// other timings no one matrix can be sampled (balls bouncing with other periods along x and y),
// and a matrix of one would hide the other's.
//
// So the view's layer gets the product in the render server, as one group of animations: Core
// Animation applies additive animations of `transform` one over the other in the group's order —
// after a non-additive animation that holds the identity: the origin's way back, T, R, S, X and
// the origin's way there. A property an animation animates is a factor of its own with that
// animation's timing; where the animation has no effect (its delay, after its end) a constant
// factor of the base takes its place, by CSS's fill; the properties no animation animates, and
// the origin, are constants. One group: Core Animation keeps a layer's own animations sorted by
// `beginTime`, which would reorder factors that start at other times; a group keeps its order,
// its children's times relative to its own.
//
// No timelines and no `animation-end` watchers (the engine times events); the group is
// used only when one of the animations can't animate the sub-key paths (they compose there by
// themselves). The last factor is the parent's perspective and the flattening into the parent's
// plane (`Transforms3D.flatFactor`).

internal import UIKit

extension CssPaint.KeyframeRunner {
    /// The key of the group: one of the view's keyframe animations' keys, removed with them, and
    /// put on top again over a transition of the matrix.
    static let layersKey = "css.anim.layers|transform"

    /// The animations of `list` that animate the view's own matrix.
    private static func transforming(_ list: [CssPaint.AnimationSpec]) -> [CssPaint.AnimationSpec] {
        list.filter { a in
            a.iterations != 0 && a.duration > 0 && a.tracks.contains { CssPaint.ViewTransform.own.contains($0.style) }
        }
    }

    /// Whether the view's matrix must be composed in the render server: two or more of its
    /// animations animate its transform properties, and one of them needs a matrix.
    static func layeredTransforms(_ view: UIView, paint: CssPaint.ViewPaint, _ list: [CssPaint.AnimationSpec]) -> Bool {
        let touching = transforming(list)
        guard touching.count >= 2 else { return false }
        let model = paint.transformStyles
        guard CssPaint.IndividualTransforms.eligible(model, view: view) else { return true }
        return touching.contains { a in
            componentLists(a.tracks.filter { CssPaint.ViewTransform.own.contains($0.style) }, model: model) == nil
        }
    }

    /// The factors of the view's matrix on its layer, in their order: one group of animations.
    static func putLayers(_ view: UIView, paint: CssPaint.ViewPaint, _ list: [CssPaint.AnimationSpec], runs: [UInt32: Run]) {
        typealias SID = CssPaint.SID
        let layer = view.layer
        let model = paint.transformStyles
        let size = view.bounds.size
        let props: [(UInt16, CssPaint.StyleValue)] = [(SID.translate, model.translate), (SID.rotate, model.rotate),
                                                      (SID.scale, model.scale), (SID.transform, model.transform)]
        // The animation of each property: the last of the list that animates it (CSS); the
        // origin's too.
        var owner: [UInt16: (CssPaint.AnimationSpec, CssPaint.TrackSpec, Run)] = [:]
        for a in transforming(list) {
            guard let run = runs[a.id] else { continue }
            for t in a.tracks where CssPaint.ViewTransform.own.contains(t.style) { owner[t.style] = (a, t, run) }
        }
        /// The origin's way back (`sign` 1) or there (−1): the move of the origin from the center.
        func originMove(_ v: CssPaint.StyleValue, sign: CGFloat) -> CATransform3D {
            let o = CssPaint.ViewTransform().with(SID.transformOrigin, v).origin
            let at: (x: CGFloat, y: CGFloat, z: CGFloat) = o.count >= 2
                ? (CGFloat(o[0]), CGFloat(o[1]), o.count >= 3 ? CGFloat(o[2]) : 0)
                : (size.width / 2, size.height / 2, 0)
            return CATransform3DMakeTranslation(sign * (at.x - size.width / 2), sign * (at.y - size.height / 2), sign * at.z)
        }
        let baseOrigin = model.value(of: SID.transformOrigin)
        // An origin not set is the center: interpolated from there (CSS's `50% 50%`).
        let center = CssPaint.StyleValue.numbers([Float(size.width / 2), Float(size.height / 2), 0])
        let now = CACurrentMediaTime()
        let group = Layers(begin: layer.convertTime(now, from: nil), now: now, layer: layer)
        group.children.append(group.constant(CATransform3DIdentity, additive: false))
        /// One factor: the property's base, or its animation.
        func factor(_ style: UInt16, base: CssPaint.StyleValue, matrix: @escaping (CssPaint.StyleValue) -> CATransform3D) {
            guard let (a, spec, run) = owner[style] else {
                group.still(matrix(base))
                return
            }
            let fix = { (v: CssPaint.StyleValue) -> CssPaint.StyleValue in style == SID.transformOrigin && v == .null ? center : v }
            let points = spec.frames.map { Point(offset: Double($0.offset), value: fix($0.value ?? base), curve: $0.curve) }
            let track = CssPaint.BoxTrack(points: points) { x, y, p in
                (x as? CssPaint.StyleValue).flatMap { x in (y as? CssPaint.StyleValue).map { CssPaint.StyleLerp.transform(x, $0, p) } }
            }
            group.flush()
            putFactor(a, track: track, base: matrix(base), matrix: matrix, run: run, into: group)
        }
        factor(SID.transformOrigin, base: baseOrigin) { originMove($0, sign: 1) }
        for (p, value) in props { factor(p, base: value, matrix: CssPaint.Transforms3D.matrix) }
        factor(SID.transformOrigin, base: baseOrigin) { originMove($0, sign: -1) }
        group.flush()
        // A factor out of the plane: then the parent's perspective, and the product drawn flat in
        // the parent's plane (`Transforms3D.flattened`). A child of the group applies to the
        // points after the ones before it, so this is the last.
        let affine = { (v: CssPaint.StyleValue) in CssPaint.Transforms3D.isAffine(CssPaint.Transforms3D.matrix(v)) }
        let turned = props.contains { !affine($0.1) }
            || owner.values.contains { _, track, _ in track.frames.contains { $0.value.map { !affine($0) } ?? false } }
        if turned {
            group.children.append(group.constant(CssPaint.Transforms3D.flatFactor(parent: CssPaint.ViewPaint.parentPerspective(of: view))))
        }
        let g = CAAnimationGroup()
        g.animations = group.children
        g.beginTime = group.begin
        g.duration = 1e9
        g.fillMode = .both
        g.isRemovedOnCompletion = false
        let top = Float(max(UIScreen.main.maximumFramesPerSecond, 60))
        g.preferredFrameRateRange = CAFrameRateRange(minimum: min(60, top), maximum: top, preferred: top)
        CssPaint.KeyframeRunner.attach(g, to: layer, key: layersKey)
    }

    /// The group's children being built, their times relative to its `begin` (layer time).
    @MainActor final class Layers {
        let begin: CFTimeInterval
        let now: CFTimeInterval
        let layer: CALayer
        var children: [CAAnimation] = []
        /// Consecutive constants are one child: the newer applied first.
        private var pending = CATransform3DIdentity

        init(begin: CFTimeInterval, now: CFTimeInterval, layer: CALayer) {
            self.begin = begin
            self.now = now
            self.layer = layer
        }

        /// Media time `t` in the group's time.
        func time(_ t: CFTimeInterval) -> CFTimeInterval { layer.convertTime(t, from: nil) - begin }

        func constant(_ m: CATransform3D, additive: Bool = true, from: CFTimeInterval? = nil, until: CFTimeInterval? = nil) -> CABasicAnimation {
            let c = CABasicAnimation(keyPath: "transform")
            c.fromValue = NSValue(caTransform3D: m)
            c.toValue = c.fromValue
            c.isAdditive = additive
            if let from {
                c.beginTime = time(from)
                c.duration = until.map { $0 - from } ?? 1e9
            } else {
                c.beginTime = -1
                c.duration = 1e9
                c.fillMode = .both
            }
            return c
        }

        func still(_ m: CATransform3D) { pending = CATransform3DConcat(m, pending) }

        func flush() {
            guard !CATransform3DIsIdentity(pending) else { return }
            children.append(constant(pending))
            pending = CATransform3DIdentity
        }
    }

    /// One factor animated by `a`: its matrix sampled over one iteration, additive, with the
    /// animation's timing; the base where the animation has no effect, by its fill.
    private static func putFactor(_ a: CssPaint.AnimationSpec, track: CssPaint.BoxTrack, base baseMatrix: CATransform3D,
                                  matrix toMatrix: @escaping (CssPaint.StyleValue) -> CATransform3D, run: Run, into group: Layers) {
        func matrix(_ p: Double) -> CATransform3D { (track.value(at: p) as? CssPaint.StyleValue).map(toMatrix) ?? baseMatrix }
        let duration = Double(a.duration) / 1000
        let rate = Double(max(UIScreen.main.maximumFramesPerSecond, 30))
        let n = min(max(Int((duration * rate).rounded(.up)), 2), 2400)
        var times = (0...n).map { Double($0) / Double(n) }
        for j in track.jumps where j > 0 && j < 1 { times.append(j - 1e-7); times.append(j) }
        times.sort()
        var unique: [Double] = []
        for t in times where unique.last.map({ t - $0 > 1e-9 }) ?? true { unique.append(t) }
        var values = unique.map { NSValue(caTransform3D: matrix($0)) }
        var keyTimes = unique
        let reversed = a.direction == 1 || a.direction == 3
        if reversed {
            keyTimes = keyTimes.reversed().map { 1 - $0 }
            values.reverse()
        }
        let ca = CAKeyframeAnimation(keyPath: "transform")
        ca.values = values
        ca.keyTimes = keyTimes.map { NSNumber(value: $0) }
        ca.calculationMode = .linear
        ca.isAdditive = true
        ca.duration = duration
        let alternate = a.direction == 2 || a.direction == 3
        let infinite = a.iterations < 0
        let iterations: Float = infinite ? .infinity : a.iterations
        ca.autoreverses = alternate
        ca.repeatCount = alternate ? iterations / 2 : iterations
        let backwards = a.fill == 2 || a.fill == 3, forwards = a.fill == 1 || a.fill == 3
        // The progress CSS holds at the end of the last iteration.
        func endProgress() -> Double {
            let total = Double(a.iterations)
            var index = total.rounded(.down), progress = total - index
            if progress == 0 { index -= 1; progress = 1 }
            let odd = Int(max(index, 0)) % 2 == 1
            return switch a.direction {
            case 1: 1 - progress
            case 2: odd ? 1 - progress : progress
            case 3: odd ? progress : 1 - progress
            default: progress
            }
        }
        if let at = run.pausedAt {
            // Paused outside its active time, only its fill shows: a constant factor (Core
            // Animation would wrap a time offset at or past the end around to a frame inside).
            if run.outside == .after {
                group.children.append(group.constant(forwards ? matrix(endProgress()) : baseMatrix, from: group.now - 1))
                return
            }
            if run.outside == .before, !backwards {
                group.children.append(group.constant(baseMatrix, from: group.now - 1))
                return
            }
            // Paused: the factor at its time.
            ca.speed = 0
            ca.timeOffset = at
            ca.beginTime = -1
            ca.fillMode = .both
            group.children.append(ca)
            return
        }
        ca.beginTime = group.time(run.begin)
        if backwards { ca.fillMode = .backwards }
        // Before the start (a delay) without a backwards fill: the base.
        if !backwards, run.begin > group.now {
            group.children.append(group.constant(baseMatrix, from: group.now - 1, until: run.begin))
        }
        group.children.append(ca)
        // After the end: the value CSS holds at the end with a forwards fill, else the base.
        guard !infinite else { return }
        // From a hair after the end: Core Animation still shows the last frame at the end itself.
        group.children.append(group.constant(forwards ? matrix(endProgress()) : baseMatrix, from: run.begin + Double(a.iterations) * duration + 1e-6))
    }
}
