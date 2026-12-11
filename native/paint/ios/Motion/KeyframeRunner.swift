// `@keyframes` and `animation-*` on UIKit: a view's list of animations (an `Animations` record,
// key frames already resolved by the engine) played by Core Animation in the render server —
// once added, nothing here runs per frame.
//
// Per animation and layer key path one `CAKeyframeAnimation`: key times at the offsets of the
// frames that set the style, the view's base value where a frame has none (CSS's implicit end
// frames, read again when a base changes), a cubic segment's easing as its timing function, a
// `steps()` or `linear()` segment as key frames computed once; the direction by the order of the
// key frames and `autoreverses`, the iteration count as `repeatCount`, the fill as `fillMode`,
// the delay in `beginTime`, the play state as `speed`. The individual transforms animate their
// sub-key paths; a matrix they can't, and an author's `transform`, are sampled into matrices. A
// text's `color` animates the color layer of `TextColor`. An animation of a style keeps running
// over a transition of it (CSS's cascade): it is added again on top when a transition of the
// same key path is added.
//
// The engine sends each animation's key frames per style (`TrackSpec`) and how far it
// is (`elapsed`), so the host keeps no clock of its own; no timelines, no `animation-end`
// reports (the engine times events). What the box draws in key frames (radii, shadows, outline)
// is in KeyframeBox.swift, `filter` in EffectMotion.swift, the transform properties animated by
// several animations that need a matrix in KeyframeTransforms.swift.

internal import UIKit

extension CssPaint {
    @MainActor
    enum KeyframeRunner {
        static func caKey(_ id: UInt32, _ key: String) -> String { "css.anim.\(id)|\(key)" }

        /// A point of a property's key frames: its offset, its value as the layer holds it, and
        /// the easing of the segment that starts there.
        struct Point {
            var offset: Double
            var value: Any
            var curve: MotionCurve
        }

        /// A transition of `key` was just added to `layer`: the keyframe animations of that key
        /// path go on top again, so they show over it.
        static func reassert(_ layer: CALayer, key: String) {
            for name in layer.animationKeys() ?? [] where name.hasPrefix("css.anim.") && (name.hasSuffix("|\(key)") || name.hasSuffix("|\(key)#hold")) {
                guard let a = layer.animation(forKey: name) else { continue }
                layer.removeAnimation(forKey: name)
                layer.add(a, forKey: name)
            }
        }

        /// Every Core Animation animation of the view's keyframe animations.
        static func removeAll(_ view: UIView, paint: ViewPaint) {
            for layer in layers(of: view, paint: paint) {
                for key in layer.animationKeys() ?? [] where key.hasPrefix("css.anim.") { layer.removeAnimation(forKey: key) }
            }
        }

        private static func layers(of view: UIView, paint: ViewPaint) -> [CALayer] {
            var out: [CALayer] = [view.layer]
            if let o = paint.colorOverlay { out.append(o.layer) }
            if let o = paint.decorationOverlay { out.append(o.layer) }
            // What the box draws: its shapes, its shadows, its outline, its clip path.
            for l in paint.box?.drawnLayers(view) ?? [] where !out.contains(where: { $0 === l }) { out.append(l) }
            let colors = [SID.backgroundColor, SID.outlineColor] + Array(SID.borderColor)
            for style in colors {
                for (l, _) in TransitionRunner.targets(style, view: view, paint: paint) where !out.contains(where: { $0 === l }) { out.append(l) }
            }
            return out
        }

        /// Where an animation is in its time when its record arrives: the engine says how far.
        static func run(_ a: AnimationSpec, now: CFTimeInterval) -> Run {
            // When its active time began (after its delay).
            var run = Run(begin: now + Double(a.delay - a.elapsed) / 1000, pausedAt: nil)
            guard a.paused else { return run }
            // Paused: held where it is in its active time — or outside it, before its delay is
            // over or at and after the end of its last iteration, where only its fill shows.
            let active = Double(a.elapsed - a.delay) / 1000
            run.pausedAt = max(active, 0)
            if active < 0 {
                run.outside = .before
            } else if a.iterations >= 0, active >= Double(a.iterations) * Double(a.duration) / 1000 {
                run.outside = .after
            }
            return run
        }

        /// A Core Animation animation of a build: its layer and its key there.
        struct Built {
            weak var layer: CALayer?
            let key: String
        }

        /// The build under way: the delegate its animations get, and what it added.
        private static var building: (delegate: AnimationsStopped, added: [Built])?

        /// Puts an animation of the build under way on its layer.
        static func attach(_ animation: CAAnimation, to layer: CALayer, key: String) {
            if building != nil {
                animation.delegate = building?.delegate
                building?.added.append(Built(layer: layer, key: key))
            }
            layer.add(animation, forKey: key)
        }

        /// Whether an animation of a build is no longer on its layer.
        static func missing(_ built: [Built]) -> Bool {
            built.contains { b in b.layer.map { $0.animation(forKey: b.key) == nil } ?? false }
        }

        /// Builds the view's animations from `list`, each where `runs` says it is: everything of
        /// the earlier build goes (the base values may have changed). Returns what it added;
        /// `delegate` hears of each one that stops before its end.
        static func build(_ view: UIView, paint: ViewPaint, _ list: [AnimationSpec], runs: [UInt32: Run], delegate: AnimationsStopped) -> [Built] {
            building = (delegate, [])
            defer { building = nil }
            removeAll(view, paint: paint)
            // The box draws what the key frames animate (a painter for the radii, a layer per
            // shadow, the outline's ring) before they are added to its layers.
            prepareBox(view, paint: paint, list)
            // Several animations on the view's matrix, one of which needs a matrix: composed in
            // the render server, each property with its own animation's timing.
            let layered = layeredTransforms(view, paint: paint, list)
            var inked = false
            for a in list where a.iterations != 0 && a.duration > 0 {
                guard let run = runs[a.id] else { continue }
                if add(a, run: run, to: view, paint: paint, layered: layered) { inked = true }
            }
            if layered { putLayers(view, paint: paint, list, runs: runs) }
            paint.keyframeInk = inked
            if !inked, let label = view as? UILabel, let o = paint.colorOverlay, o.layer.animation(forKey: "css.backgroundColor") == nil {
                TextColor.finish(label, paint: paint)
            }
            // The decoration lines' color layer goes when neither key frames nor a transition
            // run on it.
            if let label = view as? UILabel, let o = paint.decorationOverlay, (o.layer.animationKeys() ?? []).isEmpty {
                TextColor.finishDecoration(label, paint: paint)
            }
            return building?.added ?? []
        }

        struct Run {
            /// Media time its active time began.
            var begin: CFTimeInterval
            /// While paused: how far into its active time, seconds.
            var pausedAt: Double?
            /// While paused outside its active time: which side. Core Animation can't be asked
            /// for such a moment with a time offset: at or past an animation's end it wraps
            /// around to a frame inside it, and before its start it shows the first frame whatever
            /// the fill. So there the fill is applied here (`schedule`, `hold`).
            var outside: Outside?

            enum Outside { case before, after }
        }

        /// Adds `a`'s Core Animation animations; whether one of them runs on the text's color
        /// layer.
        private static func add(_ a: AnimationSpec, run: Run, to view: UIView, paint: ViewPaint, layered: Bool) -> Bool {
            var inked = false
            let model = paint.transformStyles
            let transformTracks = a.tracks.filter { ViewTransform.own.contains($0.style) }
            if !transformTracks.isEmpty, !layered {
                if let components = componentLists(transformTracks, model: model), IndividualTransforms.eligible(model, view: view) {
                    for (key, points) in components.sorted(by: { $0.key < $1.key }) {
                        put(points, key: key, on: view.layer, a, run: run)
                    }
                } else {
                    putMatrix(a, tracks: transformTracks, view: view, model: model, run: run, sublayer: false)
                }
            }
            let perspective = a.tracks.filter { $0.style == SID.perspective || $0.style == SID.perspectiveOrigin }
            if !perspective.isEmpty {
                putMatrix(a, tracks: perspective, view: view, model: model, run: run, sublayer: true)
                // The children turned in 3D hold the perspective in their own matrices
                // (`ViewPaint.parentPerspective`), which these key frames don't sample.
                if !paint.turnedChildren(view).isEmpty {
                    report("@keyframes of perspective don't move the children turned in 3D: they show the base perspective")
                }
            }
            // What the box draws through its geometry: sampled once per iteration.
            let drawn = a.tracks.filter { boxDrawn($0.style) }
            if !drawn.isEmpty { putBox(a, tracks: drawn, view: view, paint: paint, run: run) }
            // `filter`: its `opacity()` is a factor of the layer's opacity, with `opacity` itself.
            var opacityTaken = false
            if let filter = a.tracks.first(where: { $0.style == SID.filter }) {
                opacityTaken = putFilter(a, filter: filter, opacity: a.tracks.first { $0.style == SID.opacity }, view: view, paint: paint, run: run)
            }
            for track in a.tracks where !ViewTransform.own.contains(track.style) && !perspective.contains(where: { $0.style == track.style })
                && !boxDrawn(track.style) && track.style != SID.filter {
                switch track.style {
                case SID.opacity where opacityTaken:
                    continue
                case SID.clipPath:
                    // Paths of the same commands interpolate point by point; others, and `none`
                    // (drawn as everything), switch at the eased middle.
                    guard let clip = paint.box?.clipPath else { continue }
                    let base: CGPath = clip.path
                    let points = list(track, base: base) { v -> Any? in
                        if case .path(let p) = v, !p.commands.isEmpty { return ClipPath.path(p) as CGPath }
                        return ClipPath.everything
                    }
                    put(points, key: "path", on: clip.layer, a, run: run)
                case SID.opacity:
                    let points = list(track, base: view.layer.opacity as Float) { TransitionRunner.layerValue($0, style: track.style, view: view, paint: paint) }
                    put(points, key: "opacity", on: view.layer, a, run: run)
                case _ where track.style == SID.backgroundColor || SID.borderColor.contains(track.style) || track.style == SID.outlineColor:
                    for (layer, key) in TransitionRunner.targets(track.style, view: view, paint: paint) {
                        let base = layer.value(forKeyPath: key) ?? UIColor.clear.cgColor
                        let points = list(track, base: base) { TransitionRunner.layerValue($0, style: track.style, view: view, paint: paint) }
                        put(points, key: key, on: layer, a, run: run)
                    }
                case SID.textDecorationColor:
                    // The decoration lines' own color layer; `currentcolor` is the text's.
                    guard let label = view as? UILabel, let overlay = TextColor.decorationOverlay(label, paint: paint) else { continue }
                    let base = TextColor.ownDecoration(label, paint: paint)
                    let points = list(track, base: base) { (ColorRoles.color($0) ?? .label).resolvedColor(with: label.traitCollection).cgColor }
                    put(points, key: "backgroundColor", on: overlay.layer, a, run: run)
                case SID.color:
                    guard let label = view as? UILabel, let overlay = TextColor.overlay(label, paint: paint) else { continue }
                    let base = TextColor.own(label, paint: paint)
                    let points = list(track, base: base) { (ColorRoles.color($0) ?? .label).resolvedColor(with: label.traitCollection).cgColor }
                    put(points, key: "backgroundColor", on: overlay.layer, a, run: run)
                    inked = true
                default:
                    report("@keyframes of style #\(track.style) isn't played yet: it shows its base value")
                }
            }
            return inked
        }

        /// The key frames of a track as layer values: a frame without a value takes `base`.
        static func list(_ track: TrackSpec, base: Any, _ value: (StyleValue) -> Any?) -> [Point] {
            track.frames.compactMap { f in
                let v: Any? = f.value.map(value) ?? base
                return v.map { Point(offset: Double(min(max(f.offset, 0), 1)), value: $0, curve: f.curve) }
            }
        }

        /// The key frames of each sub-key path of the individual transforms, or `nil` when a
        /// value isn't theirs alone (the matrix is sampled then).
        static func componentLists(_ tracks: [TrackSpec], model: ViewTransform) -> [String: [Point]]? {
            guard !tracks.contains(where: { $0.style == SID.transform || $0.style == SID.transformOrigin }) else { return nil }
            var out: [String: [Point]] = [:]
            for track in tracks {
                guard let keys = IndividualTransforms.keys(track.style), let base = IndividualTransforms.components(model) else { return nil }
                for key in keys {
                    var points: [Point] = []
                    for f in track.frames {
                        let c: Double?
                        if let v = f.value {
                            c = IndividualTransforms.components(model.with(track.style, v))?[key]
                            if c == nil { return nil }
                        } else {
                            c = base[key]
                        }
                        points.append(Point(offset: Double(f.offset), value: NSNumber(value: c ?? 0), curve: f.curve))
                    }
                    // A component that never moves needs no animation.
                    if Set(points.compactMap { ($0.value as? NSNumber)?.doubleValue }).count > 1 { out[key] = points }
                }
            }
            return out
        }

        /// The view's matrix sampled at the display's rate over one iteration, each transform
        /// style interpolated between its own key frames as CSS does, composed in CSS's order —
        /// or, for `perspective` and `perspective-origin`, the children's perspective.
        private static func putMatrix(_ a: AnimationSpec, tracks: [TrackSpec], view: UIView, model: ViewTransform, run: Run, sublayer: Bool) {
            let size = view.bounds.size
            // An origin not set is the center: interpolated from there (CSS's `50% 50%`).
            let center = StyleValue.numbers([Float(size.width / 2), Float(size.height / 2), 0])
            let lists: [(UInt16, [Point])] = tracks.map { track in
                let base = model.value(of: track.style)
                let fix = { (v: StyleValue) -> StyleValue in
                    (track.style == SID.transformOrigin || track.style == SID.perspectiveOrigin) && v == .null ? center : v
                }
                return (track.style, track.frames.map { Point(offset: Double($0.offset), value: fix($0.value ?? base), curve: $0.curve) })
            }
            let jumps = lists.flatMap { $0.1.dropFirst().dropLast().map(\.offset) }
            // The view's own matrix is drawn flat, with its parent's perspective (`ViewTransform.drawn`).
            let parent = sublayer ? nil : ViewPaint.parentPerspective(of: view)
            putSampled(a, run: run, jumps: jumps, targets: [(view.layer, sublayer ? "sublayerTransform" : "transform")]) { p in
                var t = model
                for (style, points) in lists {
                    if let v = value(points, at: p, mix: { x, y, q in (x as? StyleValue).flatMap { x in (y as? StyleValue).map { StyleLerp.transform(x, $0, q) } } }) as? StyleValue {
                        t = t.with(style, v)
                    }
                }
                return [NSValue(caTransform3D: sublayer ? t.sublayer(size: size) : t.drawn(size: size, parent: parent))]
            }
        }

        /// Properties sampled at the display's rate over one iteration, and at both sides of
        /// each key frame: `values(p)` gives each target's value at progress `p`; played as
        /// linear key frames by Core Animation.
        static func putSampled(_ a: AnimationSpec, run: Run, jumps: [Double], targets: [(CALayer, String)], values: (Double) -> [Any]) {
            guard !targets.isEmpty else { return }
            let duration = Double(a.duration) / 1000
            let rate = Double(max(UIScreen.main.maximumFramesPerSecond, 30))
            let n = min(max(Int((duration * rate).rounded(.up)), 2), 2400)
            var times = (0...n).map { Double($0) / Double(n) }
            for j in jumps where j > 0 && j < 1 {
                times.append(j - 1e-7)
                times.append(j)
            }
            times.sort()
            var unique: [Double] = []
            for t in times where unique.last.map({ t - $0 > 1e-9 }) ?? true { unique.append(t) }
            let rows = unique.map(values)
            let reversed = a.direction == 1 || a.direction == 3
            for (index, (layer, key)) in targets.enumerated() {
                var keyTimes = unique
                var column = rows.map { $0[index] }
                if reversed {
                    keyTimes = keyTimes.reversed().map { 1 - $0 }
                    column.reverse()
                }
                let ca = CAKeyframeAnimation(keyPath: key)
                ca.values = column
                ca.keyTimes = keyTimes.map { NSNumber(value: $0) }
                ca.calculationMode = .linear
                schedule(ca, a, run: run, layer: layer, key: key)
                hold(key: key, on: layer, a, run: run) { values($0)[index] }
            }
        }

        /// One property's key frames as a `CAKeyframeAnimation` of `key` on `layer`.
        static func put(_ points: [Point], key: String, on layer: CALayer, _ a: AnimationSpec, run: Run) {
            guard points.count >= 2 else { return }
            let mix = Interpolation.mix
            let duration = Double(a.duration) / 1000
            let rate = Double(max(UIScreen.main.maximumFramesPerSecond, 30))
            var times: [Double] = [points[0].offset]
            var values: [Any] = [points[0].value]
            var fns: [CAMediaTimingFunction] = []
            let linear = CAMediaTimingFunction(name: .linear)
            for i in 0..<(points.count - 1) {
                let p = points[i], q = points[i + 1]
                let span = q.offset - p.offset
                switch p.curve {
                case .steps(let n, let position) where span > 0:
                    let count = max(n, 1)
                    var held = values.last!
                    for s in 0..<count {
                        let t = p.offset + span * Double(s) / Double(count)
                        let h = mix(p.value, q.value, EasingCurve.steps((Double(s) + 0.5) / Double(count), count: count, position: position)) ?? q.value
                        // A jump: the value before it held up to a hair before `t`, the new one
                        // from `t` on (CSS: at the boundary the step has been taken).
                        times.append(max(times.last!, t - 1e-7)); values.append(held); fns.append(linear)
                        times.append(t); values.append(h); fns.append(linear)
                        held = h
                    }
                    times.append(max(times.last!, q.offset - 1e-7)); values.append(held); fns.append(linear)
                    times.append(q.offset); values.append(q.value); fns.append(linear)
                case _ where span > 0 && mix(p.value, q.value, 0.5) == nil:
                    // Values that don't interpolate: CSS's discrete animation, the first value up
                    // to the eased middle, then the second.
                    let j = p.offset + span * middle(p.curve)
                    times.append(max(times.last!, j - 1e-7)); values.append(p.value); fns.append(linear)
                    times.append(j); values.append(q.value); fns.append(linear)
                    times.append(q.offset); values.append(q.value); fns.append(linear)
                case .points, .spring:
                    let m = min(max(Int((span * duration * rate).rounded(.up)), 4), 1200)
                    for j in 1...m {
                        let local = Double(j) / Double(m)
                        times.append(p.offset + span * local)
                        values.append(mix(p.value, q.value, progress(p.curve, local)) ?? q.value)
                        fns.append(linear)
                    }
                default:
                    let (x1, y1, x2, y2): (Float, Float, Float, Float) = if case .cubic(let a, let b, let c, let d) = p.curve { (a, b, c, d) } else { (0.25, 0.1, 0.25, 1) }
                    times.append(q.offset); values.append(q.value)
                    fns.append(CAMediaTimingFunction(controlPoints: x1, y1, x2, y2))
                }
            }
            let ca = CAKeyframeAnimation(keyPath: key)
            ca.calculationMode = .linear
            if a.direction == 1 || a.direction == 3 {
                // Played backward: CSS's reverse direction takes the curve backward, so each
                // segment's easing becomes its mirror.
                times = times.reversed().map { 1 - $0 }
                values = values.reversed()
                fns = fns.reversed().map(mirror)
            }
            ca.keyTimes = times.map { NSNumber(value: $0) }
            ca.values = values
            ca.timingFunctions = fns
            schedule(ca, a, run: run, layer: layer, key: key)
            hold(key: key, on: layer, a, run: run) { value(points, at: $0, mix: mix) }
        }

        /// A curve's output at progress `t` of its segment.
        static func progress(_ curve: MotionCurve, _ t: Double) -> Double {
            switch curve {
            case .cubic(let a, let b, let c, let d): EasingCurve.cubic(t, (a, b, c, d))
            case .steps(let n, let position): EasingCurve.steps(t, count: n, position: position)
            case .points(let points): EasingCurve.linear(t, points)
            // The engine sends a spring segment as points.
            case .spring: t
            }
        }

        /// Where in its segment a curve reaches the middle: where a discrete value switches.
        static func middle(_ curve: MotionCurve) -> Double {
            var lo = 0.0, hi = 1.0
            for _ in 0..<30 {
                let m = (lo + hi) / 2
                if progress(curve, m) < 0.5 { lo = m } else { hi = m }
            }
            return hi
        }

        /// The value a finished animation holds under `animation-fill-mode: forwards` or `both`:
        /// CSS's, at the directed progress of the end of its last iteration — Core Animation's
        /// own fill takes the value just before the end, which differs where a step jumps there
        /// or a fractional count ends inside an iteration. A still animation of that value from
        /// the end on, added over it.
        private static func hold(key: String, on layer: CALayer, _ a: AnimationSpec, run: Run, value: (Double) -> Any?) {
            // Also for an animation paused at or after its end: its end value is all it shows.
            guard a.fill == 1 || a.fill == 3, a.iterations >= 0, run.pausedAt == nil || run.outside == .after else { return }
            let total = Double(a.iterations)
            var index = total.rounded(.down), progress = total - index
            if progress == 0 { index -= 1; progress = 1 }
            let odd = Int(max(index, 0)) % 2 == 1
            let directed: Double = switch a.direction {
            case 1: 1 - progress
            case 2: odd ? 1 - progress : progress
            case 3: odd ? progress : 1 - progress
            default: progress
            }
            guard let value = value(directed) else { return }
            let h = CABasicAnimation(keyPath: key)
            h.fromValue = value
            h.toValue = value
            h.duration = .infinity
            // From its end on; paused after it: from now on.
            if run.outside != .after {
                h.beginTime = layer.convertTime(run.begin, from: nil) + total * Double(a.duration) / 1000
            }
            h.isRemovedOnCompletion = false
            attach(h, to: layer, key: caKey(a.id, key) + "#hold")
        }

        /// A property's value at progress `p` of one iteration, as CSS computes it.
        static func value(_ points: [Point], at p: Double, mix: (Any?, Any?, Double) -> Any?) -> Any? {
            guard let first = points.first else { return nil }
            if p <= first.offset { return first.value }
            for i in 0..<(points.count - 1) {
                let a = points[i], b = points[i + 1]
                if p <= b.offset {
                    let span = b.offset - a.offset
                    let q = span > 0 ? (p - a.offset) / span : 1
                    let e = progress(a.curve, q)
                    // Values that don't interpolate switch at the eased middle (CSS's discrete).
                    return mix(a.value, b.value, e) ?? (e < 0.5 ? a.value : b.value)
                }
            }
            return points.last?.value
        }

        /// The easing of a segment played backward: `cubic-bezier(1 − x2, 1 − y2, 1 − x1, 1 − y1)`.
        private static func mirror(_ f: CAMediaTimingFunction) -> CAMediaTimingFunction {
            var c1 = [Float](repeating: 0, count: 2), c2 = [Float](repeating: 0, count: 2)
            f.getControlPoint(at: 1, values: &c1)
            f.getControlPoint(at: 2, values: &c2)
            return CAMediaTimingFunction(controlPoints: 1 - c2[0], 1 - c2[1], 1 - c1[0], 1 - c1[1])
        }

        /// Iterations, direction, fill, delay and play state, then the animation goes on the layer.
        private static func schedule(_ ca: CAKeyframeAnimation, _ a: AnimationSpec, run: Run, layer: CALayer, key: String) {
            // Paused outside its active time, only its fill shows (CSS Animations 1 §3.9): after
            // its end what `hold` holds, else the style's own value; before its start its first
            // frame with a backwards fill (below, at no time into it), else the style's own value.
            if let outside = run.outside, outside == .after || !(a.fill == 2 || a.fill == 3) { return }
            ca.duration = Double(a.duration) / 1000
            let alternate = a.direction == 2 || a.direction == 3
            let iterations: Float = a.iterations < 0 ? .infinity : a.iterations
            ca.autoreverses = alternate
            ca.repeatCount = alternate ? iterations / 2 : iterations
            switch a.fill {
            case 1: ca.fillMode = .forwards
            case 2: ca.fillMode = .backwards
            case 3: ca.fillMode = .both
            default: break
            }
            if let at = run.pausedAt {
                ca.speed = 0
                ca.timeOffset = at
            } else {
                ca.beginTime = layer.convertTime(run.begin, from: nil)
            }
            let top = Float(max(UIScreen.main.maximumFramesPerSecond, 60))
            ca.preferredFrameRateRange = CAFrameRateRange(minimum: min(60, top), maximum: top, preferred: top)
            // Kept on the layer until the runner removes it: without a fill, a kept animation that
            // has ended shows nothing (the model's value).
            ca.isRemovedOnCompletion = false
            attach(ca, to: layer, key: caKey(a.id, key))
        }
    }

    /// Values between two transform style values for the sampled matrix: the same functions
    /// argument by argument (CSS Transforms 2 §9), else the second from the middle on.
    enum StyleLerp {
        static func transform(_ a: StyleValue, _ b: StyleValue, _ p: Double) -> StyleValue {
            let fa: [Transform3Function], fb: [Transform3Function]
            switch (a, b) {
            case (.transform3(let x), .transform3(let y)): (fa, fb) = (x, y)
            case (.null, .transform3(let y)): (fa, fb) = (y.map(identity), y)
            case (.transform3(let x), .null): (fa, fb) = (x, x.map(identity))
            // A perspective's length; an origin's coordinates (an absent `z` is 0).
            case (.number(let x), .number(let y)): return .number(Float(Double(x) + (Double(y) - Double(x)) * p))
            case (.numbers(let x), .numbers(let y)):
                let n = max(x.count, y.count)
                return .numbers((0..<n).map { i in
                    let u = Double(i < x.count ? x[i] : 0), w = Double(i < y.count ? y[i] : 0)
                    return Float(u + (w - u) * p)
                })
            default: return p < 0.5 ? a : b
            }
            guard fa.count == fb.count, zip(fa, fb).allSatisfy({ $0.op == $1.op && $0.args.count == $1.args.count }) else {
                return p < 0.5 ? a : b
            }
            return .transform3(zip(fa, fb).map { x, y in
                Transform3Function(x.op, zip(x.args, y.args).map { Float(Double($0) + (Double($1) - Double($0)) * p) })
            })
        }

        /// The identity of a function's kind, for interpolating from or to none.
        private static func identity(_ f: Transform3Function) -> Transform3Function {
            switch f.op {
            case .scale: Transform3Function(.scale, [1, 1, 1])
            case .rotate: Transform3Function(.rotate, Array(f.args.prefix(3)) + [0])
            case .perspective: Transform3Function(.perspective, [0])
            case .matrix: Transform3Function(.matrix, [1, 0, 0, 1, 0, 0])
            case .matrix3d: Transform3Function(.matrix3d, [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1])
            default: Transform3Function(f.op, f.args.map { _ in 0 })
            }
        }
    }
}
