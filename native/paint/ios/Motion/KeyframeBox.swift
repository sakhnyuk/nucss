// Keyframe animations of what the box draws on UIKit: the radii, `box-shadow`, `outline-width` and
// `outline-offset` aren't layer properties — the box computes its paths from them. As a radius
// transition does, the animation is sampled once per display frame of one iteration: each style
// interpolated between its own key frames as CSS does, the box's geometry computed from them, and
// every layer that follows it given its value at that frame — the background's and the border's
// paths, each shadow's path, offset, blur and color, the outline's ring. Core Animation plays
// those key frames with the animation's iterations, direction, fill and delay; the main thread
// does nothing more until the next change. The box keeps a layer for every shadow the key frames
// have (`ShadowSlots`); shadows that differ in `inset`, and clip paths of other shapes, switch at
// the eased middle (CSS's discrete interpolation).
//
// The engine sends each animation's key frames per style (`TrackSpec`), so a track is read from
// them;
// the box belongs to a `ViewPaint`; `accent-color` in key frames is left out (no control here
// takes a tint).

internal import UIKit

extension CssPaint {
    /// The shadow layers a keyframe animation of `box-shadow` needs: one per index and `inset`
    /// that a key frame or the base has, the base's shadow there (else a transparent one).
    struct ShadowSlots: Equatable {
        struct Key: Equatable {
            var index: Int
            var inset: Bool
        }

        private(set) var keys: [Key] = []
        /// The shadows the painter draws (its model values).
        private(set) var slots: [Shadow] = []
        private(set) var transparent: Set<Int> = []
        /// How far the outer shadows of every key frame reach.
        private(set) var reach: CGFloat = 0

        @MainActor init(base: [Shadow], lists: [[Shadow]]) {
            let all = [base] + lists
            let n = all.map(\.count).max() ?? 0
            for i in 0..<n {
                for inset in [false, true] {
                    guard let some = all.first(where: { i < $0.count && $0[i].inset == inset }) else { continue }
                    keys.append(Key(index: i, inset: inset))
                    if i < base.count, base[i].inset == inset {
                        slots.append(base[i])
                    } else {
                        transparent.insert(slots.count)
                        slots.append(Shadow(x: 0, y: 0, blur: 0, spread: 0, inset: inset, color: some[i].color))
                    }
                }
            }
            reach = all.map { ShadowPainter.reach($0.filter { !$0.inset }) }.max() ?? 0
        }
    }

    /// A shadow with its color resolved, as key frames interpolate it.
    struct DrawnShadow {
        var x: Double
        var y: Double
        var blur: Double
        var spread: Double
        var inset: Bool
        var color: CGColor

        var shadow: Shadow {
            Shadow(x: Float(x), y: Float(y), blur: Float(blur), spread: Float(spread), inset: inset, color: .null)
        }

        @MainActor static func list(_ v: StyleValue, _ view: UIView) -> [DrawnShadow] {
            guard case .shadows(let l) = v else { return [] }
            return l.map {
                DrawnShadow(x: Double($0.x), y: Double($0.y), blur: Double($0.blur), spread: Double($0.spread), inset: $0.inset,
                            color: (ColorRoles.color($0.color) ?? .black).resolvedColor(with: view.traitCollection).cgColor)
            }
        }

        /// A shadow of zero lengths in `color` made transparent (CSS's padding of the shorter list).
        static func transparent(inset: Bool, color: CGColor? = nil) -> DrawnShadow {
            DrawnShadow(x: 0, y: 0, blur: 0, spread: 0, inset: inset, color: color?.copy(alpha: 0) ?? CGColor(gray: 0, alpha: 0))
        }

        /// Two lists shadow by shadow, the shorter padded with transparent shadows of the other's
        /// `inset`; `nil` where a pair differs in `inset` (the lists switch then).
        static func mix(_ a: Any?, _ b: Any?, _ p: Double) -> Any? {
            guard let a = a as? [DrawnShadow], let b = b as? [DrawnShadow] else { return nil }
            var out: [DrawnShadow] = []
            for i in 0..<max(a.count, b.count) {
                let x = i < a.count ? a[i] : transparent(inset: b[i].inset, color: b[i].color)
                let y = i < b.count ? b[i] : transparent(inset: a[i].inset, color: a[i].color)
                guard x.inset == y.inset, let c = Interpolation.mix(x.color, y.color, p), CFGetTypeID(c as CFTypeRef) == CGColor.typeID else { return nil }
                func lerp(_ u: Double, _ v: Double) -> Double { u + (v - u) * p }
                out.append(DrawnShadow(x: lerp(x.x, y.x), y: lerp(x.y, y.y), blur: lerp(x.blur, y.blur), spread: lerp(x.spread, y.spread),
                                       inset: x.inset, color: c as! CGColor))
            }
            return out
        }
    }

    /// One style's key frames and how its values interpolate.
    @MainActor
    struct BoxTrack {
        let points: [KeyframeRunner.Point]
        let mix: (Any?, Any?, Double) -> Any?

        /// Its value at progress `p` of one iteration (CSS's, discrete where values don't
        /// interpolate).
        func value(at p: Double) -> Any? {
            KeyframeRunner.value(points, at: p, mix: mix)
        }

        /// The progresses where it jumps: a step's boundaries, a discrete change's eased middle.
        var jumps: [Double] {
            var out: [Double] = []
            for i in 0..<max(points.count - 1, 0) {
                let a = points[i], b = points[i + 1]
                let span = b.offset - a.offset
                guard span > 0 else { continue }
                if case .steps(let n, _) = a.curve {
                    let count = max(n, 1)
                    for s in 0...count { out.append(a.offset + span * Double(s) / Double(count)) }
                } else if mix(a.value, b.value, 0.5) == nil {
                    out.append(a.offset + span * KeyframeRunner.middle(a.curve))
                }
            }
            return out
        }
    }
}

extension CssPaint.KeyframeRunner {
    /// Styles whose values the box draws through its geometry.
    static func boxDrawn(_ style: UInt16) -> Bool {
        CssPaint.SID.borderRadius.contains(style) || style == CssPaint.SID.boxShadow || style == CssPaint.SID.outlineWidth
            || style == CssPaint.SID.outlineOffset
    }

    /// What the box must draw for the view's animations, drawn now when that changed.
    static func prepareBox(_ view: UIView, paint: CssPaint.ViewPaint, _ list: [CssPaint.AnimationSpec]) {
        typealias SID = CssPaint.SID
        var want = CssPaint.KeyframeDrawing()
        var lists: [[CssPaint.Shadow]] = []
        for a in list where a.iterations != 0 && a.duration > 0 {
            for track in a.tracks {
                switch track.style {
                case _ where SID.borderRadius.contains(track.style): want.shape = true
                case SID.outlineWidth, SID.outlineOffset: want.outline = true
                case SID.boxShadow:
                    for f in track.frames {
                        guard let v = f.value else { continue }
                        if case .shadows(let l) = v { lists.append(l) } else { lists.append([]) }
                    }
                case SID.clipPath: want.clip = true
                default: break
                }
            }
        }
        guard want.any || !lists.isEmpty || paint.box?.keyframes.any == true else { return }
        let box = paint.boxForMotion(view)
        if !lists.isEmpty { want.shadows = CssPaint.ShadowSlots(base: box.shadows, lists: lists) }
        guard want != box.keyframes else { return }
        box.keyframes = want
        box.repaint(view)
    }

    /// The key frames of the drawn styles of `tracks` sampled through the box's geometry.
    static func putBox(_ a: CssPaint.AnimationSpec, tracks: [CssPaint.TrackSpec], view: UIView, paint: CssPaint.ViewPaint, run: Run) {
        typealias SID = CssPaint.SID
        typealias BoxStyle = CssPaint.BoxStyle
        guard let box = paint.box else { return }
        func track(_ style: UInt16) -> CssPaint.TrackSpec? { tracks.first { $0.style == style } }
        var radii: [(Int, CssPaint.BoxTrack)] = []
        for (corner, style) in SID.borderRadius.enumerated() {
            guard let t = track(style) else { continue }
            let points = list(t, base: box.radii[corner]) { BoxStyle.radius($0) }
            radii.append((corner, CssPaint.BoxTrack(points: points, mix: mixRadius)))
        }
        func number(_ style: UInt16, base: Double) -> CssPaint.BoxTrack? {
            guard let t = track(style) else { return nil }
            let points = list(t, base: base) { v -> Any? in
                if case .number(let n) = v { return Double(n) }
                return base
            }
            return CssPaint.BoxTrack(points: points) { x, y, p in
                guard let x = x as? Double, let y = y as? Double else { return nil }
                return x + (y - x) * p
            }
        }
        let outlineWidth = number(SID.outlineWidth, base: box.outline.width)
        let outlineOffset = number(SID.outlineOffset, base: box.outline.offset)
        let baseShadows = CssPaint.DrawnShadow.list(.shadows(box.shadows), view)
        let shadows = track(SID.boxShadow).map {
            CssPaint.BoxTrack(points: list($0, base: baseShadows) { CssPaint.DrawnShadow.list($0, view) }, mix: CssPaint.DrawnShadow.mix)
        }
        let continuous = box.squircle
        typealias Value = (CssPaint.BoxGeometry, Drawn) -> Any
        var targets: [(CALayer, String, Value)] = []
        if !radii.isEmpty {
            for t in box.shapeTargets(view, withShadows: shadows == nil, withOutline: false) {
                targets.append((t.layer, t.key, { g, _ in t.path(g) }))
            }
        }
        if !radii.isEmpty || outlineWidth != nil || outlineOffset != nil {
            for (layer, path) in box.outlineLayers() {
                targets.append((layer, "path", { g, d in path(g, d.outlineWidth, d.outlineOffset) }))
            }
        }
        if shadows != nil, let slots = box.keyframes.shadows, let painter = box.shadowPainter {
            for (j, layer) in painter.shadowLayers.enumerated() where j < slots.keys.count {
                let key = slots.keys[j]
                let shadow = { (d: Drawn) -> CssPaint.DrawnShadow in
                    guard key.index < d.shadows.count, d.shadows[key.index].inset == key.inset else { return .transparent(inset: key.inset) }
                    return d.shadows[key.index]
                }
                targets.append((layer, "shadowPath", { g, d in CssPaint.ShadowPainter.path(g, shadow(d).shadow, continuous: continuous) }))
                targets.append((layer, "shadowOffset", { _, d in
                    let s = shadow(d)
                    return NSValue(cgSize: s.inset ? .zero : CGSize(width: s.x, height: s.y))
                }))
                targets.append((layer, "shadowRadius", { _, d in NSNumber(value: max(shadow(d).blur, 0) / 2) }))
                targets.append((layer, "shadowColor", { _, d in shadow(d).color }))
            }
            if !radii.isEmpty {
                let reach = slots.reach
                if let m = painter.outerMask { targets.append((m, "path", { g, _ in CssPaint.ShadowPainter.outerMask(g, reach: reach, continuous: continuous) })) }
                if let m = painter.innerMask { targets.append((m, "path", { g, _ in CssPaint.BoxPaths.inner(g, continuous: continuous) })) }
            }
        }
        guard !targets.isEmpty else { return }
        let (w, h) = (Double(view.bounds.width), Double(view.bounds.height))
        let widths = box.widths.map(Double.init)
        let baseRadii = box.radii
        let (baseWidth, baseOffset) = (box.outline.width, box.outline.offset)
        let all = radii.map(\.1) + [shadows, outlineWidth, outlineOffset].compactMap { $0 }
        putSampled(a, run: run, jumps: all.flatMap(\.jumps), targets: targets.map { ($0.0, $0.1) }) { p in
            var r = baseRadii
            for (corner, track) in radii {
                if let x = track.value(at: p) as? CssPaint.CornerRadius { r[corner] = x }
            }
            let g = CssPaint.BoxGeometry(width: w, height: h, widths: widths, radii: r)
            let d = Drawn(shadows: shadows.map { $0.value(at: p) as? [CssPaint.DrawnShadow] ?? [] } ?? baseShadows,
                          outlineWidth: outlineWidth?.value(at: p) as? Double ?? baseWidth,
                          outlineOffset: outlineOffset?.value(at: p) as? Double ?? baseOffset)
            return targets.map { $0.2(g, d) }
        }
    }

    /// The drawn styles at one moment besides the radii.
    struct Drawn {
        var shadows: [CssPaint.DrawnShadow]
        var outlineWidth: Double
        var outlineOffset: Double
    }

    static func mixRadius(_ a: Any?, _ b: Any?, _ p: Double) -> Any? {
        guard let a = a as? CssPaint.CornerRadius, let b = b as? CssPaint.CornerRadius else { return nil }
        return CssPaint.CornerRadius(a.x + (b.x - a.x) * p, a.y + (b.y - a.y) * p)
    }
}
