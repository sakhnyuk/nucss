// `filter` in motion on UIKit. Of `filter` this painter draws `opacity()`, a factor of the view's
// alpha, and one `drop-shadow()`, the layer's own shadow (Paint/Effects.swift): both are layer
// properties Core Animation animates in the render server.
//
// - A transition animates the layer's opacity and its shadow's offset, radius, color and opacity
//   from what is on screen to what the batch set. A side without a shadow is the other's at no
//   offset and no blur, transparent (Filter Effects 1 §12: the shorter list is padded with the
//   functions' initial values).
// - Key frames: the `opacity()` factor is sampled together with the same animation's `opacity`
//   (their product is the one layer property); the shadow's parts animate between their key frames.

internal import UIKit

extension CssPaint {
    /// A layer's shadow as it is on screen or in the model.
    struct ShadowLook {
        var offset: CGSize
        var radius: CGFloat
        var color: CGColor?
        var opacity: Float

        @MainActor init(_ layer: CALayer) {
            offset = layer.shadowOffset
            radius = layer.shadowRadius
            color = layer.shadowColor
            opacity = layer.shadowOpacity
        }

        /// No shadow, as the other end of a transition sees it: `other`'s color, nothing else.
        func padded(like other: ShadowLook) -> ShadowLook {
            guard opacity == 0 else { return self }
            var out = self
            out.offset = .zero
            out.radius = 0
            out.color = other.color
            return out
        }
    }

    @MainActor
    enum EffectMotion {
        static let shadowKeys = ["shadowOffset", "shadowRadius", "shadowColor", "shadowOpacity"]

        /// After a batch that changed `filter` with transition `t`: animates the view's layer from
        /// `opacity` and `shadow`, what was on screen before it. `ownsOpacity`: `opacity` itself
        /// transitions in the same batch and animates the layer's opacity with its own timing.
        static func transition(_ view: UIView, opacity: Any?, shadow: ShadowLook, _ t: TransitionSpec, ownsOpacity: Bool) {
            let layer = view.layer
            if !ownsOpacity {
                TransitionRunner.animate(layer, key: "opacity", from: opacity, to: layer.opacity, t, velocity: 0)
            }
            let model = ShadowLook(layer)
            let (from, to) = (shadow.padded(like: model), model.padded(like: shadow))
            guard from.opacity != 0 || to.opacity != 0 else { return }
            TransitionRunner.animate(layer, key: "shadowOffset", from: NSValue(cgSize: from.offset), to: NSValue(cgSize: to.offset), t, velocity: 0)
            TransitionRunner.animate(layer, key: "shadowRadius", from: from.radius, to: to.radius, t, velocity: 0)
            TransitionRunner.animate(layer, key: "shadowColor", from: from.color, to: to.color, t, velocity: 0)
            TransitionRunner.animate(layer, key: "shadowOpacity", from: from.opacity, to: to.opacity, t, velocity: 0)
        }

        /// Stops a transition of `filter`: the model shows.
        static func cancel(_ view: UIView) {
            for key in shadowKeys { view.layer.removeAnimation(forKey: "css.\(key)") }
        }
    }
}

extension CssPaint.KeyframeRunner {
    /// A shadow of `filter` at a key frame.
    private struct Drop {
        var x: Double
        var y: Double
        var blur: Double
        var color: CGColor
    }

    /// The key frames of `filter`: the `opacity()` factor times the animation's own `opacity`
    /// (`opacity`, its track when it has one) on the layer's opacity, and the `drop-shadow()` on
    /// the layer's shadow. Whether it took the layer's opacity, so that `opacity` isn't added too.
    static func putFilter(_ a: CssPaint.AnimationSpec, filter: CssPaint.TrackSpec, opacity: CssPaint.TrackSpec?, view: UIView,
                          paint: CssPaint.ViewPaint, run: Run) -> Bool {
        typealias Effects = CssPaint.ViewEffects
        let number: (Any?, Any?, Double) -> Any? = { x, y, p in
            guard let x = x as? Double, let y = y as? Double else { return nil }
            return x + (y - x) * p
        }
        // The factor of the alpha.
        let baseFactor = Double(paint.effects?.filterOpacity ?? 1)
        let factor = CssPaint.BoxTrack(points: list(filter, base: baseFactor) { Double(Effects.parts($0).opacity) }, mix: number)
        let fades = baseFactor != 1 || factor.points.contains { ($0.value as? Double) != 1 }
        if fades {
            let own = Double(paint.ownOpacity(view))
            let alpha = opacity.map { track in
                CssPaint.BoxTrack(points: list(track, base: own) { v -> Any? in
                    if case .number(let n) = v { return Double(min(max(n, 0), 1)) }
                    return own
                }, mix: number)
            }
            putSampled(a, run: run, jumps: factor.jumps + (alpha?.jumps ?? []), targets: [(view.layer, "opacity")]) { p in
                let o = alpha?.value(at: p) as? Double ?? own
                let f = factor.value(at: p) as? Double ?? 1
                return [NSNumber(value: o * f)]
            }
        }
        // The shadow: a frame without one is the others' at no offset and no blur, transparent.
        let traits = view.traitCollection
        func drop(_ s: (x: Float, y: Float, blur: Float, color: CssPaint.StyleValue)?) -> Drop? {
            s.map {
                Drop(x: Double($0.x), y: Double($0.y), blur: Double($0.blur),
                     color: (CssPaint.ColorRoles.color($0.color) ?? .black).resolvedColor(with: traits).cgColor)
            }
        }
        let base = drop(paint.effects?.layerShadow)
        let drops: [Drop?] = filter.frames.map { f in f.value.map { drop(Effects.parts($0).shadow) } ?? base }
        guard let some = drops.compactMap({ $0 }).first else { return fades }
        let filled = drops.map { $0 ?? Drop(x: 0, y: 0, blur: 0, color: some.color.copy(alpha: 0) ?? some.color) }
        func points(_ value: (Drop) -> Any) -> [Point] {
            zip(filter.frames, filled).map { Point(offset: Double(min(max($0.offset, 0), 1)), value: value($1), curve: $0.curve) }
        }
        let layer = view.layer
        put(points { NSValue(cgSize: CGSize(width: $0.x, height: $0.y)) }, key: "shadowOffset", on: layer, a, run: run)
        // CSS's blur radius is twice the deviation; Core Animation's radius is the deviation.
        put(points { NSNumber(value: max($0.blur, 0) / 2) }, key: "shadowRadius", on: layer, a, run: run)
        put(points { $0.color }, key: "shadowColor", on: layer, a, run: run)
        put(points { _ in NSNumber(value: 1) }, key: "shadowOpacity", on: layer, a, run: run)
        return fades
    }
}
