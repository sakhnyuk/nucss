// Box styles: `background-color`, the per-side border longhands, the per-corner radii, `overflow`,
// `corner-shape`, `box-shadow`, `background-image`, `outline-*`, `clip-path`, `mask-image`. A box
// that one `CALayer` can draw — one width and one color on every side, one circular radius on the
// rounded corners — is drawn by the view's own layer. Any other box (a bottom border only, four
// colors, radii that differ, elliptical corners, a border style other than `solid`) is drawn by
// `BoxPainter` with shape layers, as CSS draws it.
//
// Bottom to top in the view's layer: the outer shadows, the background color, the background
// layers, the border, the inset shadows; then the view's content and children; the outline above
// them all.
//
// - The box belongs to a `ViewPaint` (per-view state on any UIView); it is drawn once per batch
//   (`finish`) and on a new size.
// - `platform` keeps everything of the view's own layer the box may change (background, clipping,
//   border, corner radius and curve, mask); when every box style is back to `null` the box takes
//   its layers away and puts those back.
// - A container that clips: NitroUI owns its views' subviews, so the view clips on its own layer
//   (no clipping view of its own between it and its children): outer shadows and a drop shadow
//   are cut by `overflow: hidden`.
// - Radius transitions and shape animations: a box one layer draws at both ends animates that
//   layer's `cornerRadius`, and only another one is given to the painter for the transition's
//   time; the box keeps its layers until the transitions on them end (`inMotion`).
// - Keyframe drawing is in Motion/KeyframeBox.swift: what the box must draw while key frames of
//   its radii, shadows, outline or clip path run is `keyframes`.
// - Transitions of the outline's width and offset and of the clip path are here.
// - `visibility: hidden` takes the box's drawing away and `redraw` puts it back (Visibility.swift).
// - Not drawn: `backdrop-filter` (a `UIVisualEffectView` subview, which NitroUI's child indices would
//   count), the author-drawn button's configuration radius, preserve-3d.

internal import UIKit

extension CssPaint {
    /// What the view's own layer had before the box first changed it.
    struct PlatformBox {
        var background: UIColor?
        var clips: Bool
        var borderWidth: CGFloat
        var borderColor: CGColor?
        var cornerRadius: CGFloat
        var maskedCorners: CACornerMask
        var cornerCurve: CALayerCornerCurve
        var mask: CALayer?

        @MainActor init(_ view: UIView) {
            background = view.backgroundColor
            clips = view.clipsToBounds
            let l = view.layer
            borderWidth = l.borderWidth
            borderColor = l.borderColor
            cornerRadius = l.cornerRadius
            maskedCorners = l.maskedCorners
            cornerCurve = l.cornerCurve
            mask = l.mask
        }
    }

    /// `outline-width`, `-style`, `-color`, `-offset`.
    struct OutlineStyle {
        var width: Double = 0
        /// `LineStyle`; `none` until a style comes.
        var style: UInt16 = CssLineStyle.none.rawValue
        var color: StyleValue = .null
        var offset: Double = 0

        /// Drawn: a width and a style other than `none` and `hidden`.
        var drawn: Bool {
            width > 0 && style != CssLineStyle.none.rawValue && style != CssLineStyle.hidden.rawValue
        }

        /// Its color: the one sent; for `auto` without one the platform's ring color (the tint),
        /// else the label color.
        var resolvedColor: UIColor {
            ColorRoles.color(color) ?? (style == CssLineStyle.auto.rawValue ? .tintColor : .label)
        }
    }

    @MainActor
    final class BoxStyle {
        /// The styles a box holds.
        static let styles: Set<UInt16> = {
            var s: Set<UInt16> = [
                SID.backgroundColor, SID.overflow, SID.overflowY, SID.cornerShape, SID.boxShadow, SID.backgroundImage,
                SID.outlineWidth, SID.outlineStyle, SID.outlineColor, SID.outlineOffset, SID.clipPath, SID.maskImage,
            ]
            for r in [SID.borderWidth, SID.borderColor, SID.borderRadius, SID.borderStyle] { s.formUnion(r) }
            return s
        }()

        /// Fast membership check for box style IDs without hashing into `styles`.
        static func handles(_ style: UInt16) -> Bool {
            switch style {
            case SID.backgroundColor, SID.overflow, SID.overflowY, SID.cornerShape, SID.boxShadow, SID.backgroundImage,
                 SID.outlineWidth, SID.outlineStyle, SID.outlineColor, SID.outlineOffset, SID.clipPath, SID.maskImage,
                 SID.borderWidth, SID.borderColor, SID.borderRadius, SID.borderStyle:
                return true
            default:
                return false
            }
        }

        var widths: [CGFloat] = [0, 0, 0, 0]
        /// The border colors as sent: compared as values, since a `ColorSet` makes a new dynamic
        /// color each time.
        var colorValues: [StyleValue] = [.null, .null, .null, .null]
        /// Per corner, the horizontal and vertical radius.
        var radii: [CornerRadius] = Array(repeating: .zero, count: 4)
        /// The `background-color` wire value as sent (used for trait-dependency detection).
        private var backgroundValue: StyleValue = .null
        /// The background as the author set it (`nil`: the platform's).
        private(set) var background: UIColor?
        private var dirty = false
        /// The view's own layer before the box first changed it, which `null` returns to.
        private(set) var platform: PlatformBox?
        /// Draws the box while one layer can't (`nil` otherwise).
        private(set) var painter: BoxPainter?
        /// The bounds size the box was drawn for.
        private var paintedSize: CGSize = .zero

        var colors: [UIColor?] { colorValues.map { ColorRoles.color($0) } }

        /// The largest corner radius.
        var largestRadius: CGFloat {
            var m = 0.0
            for i in 0..<4 {
                let r = radii[i]
                if r.x > m { m = r.x }
                if r.y > m { m = r.y }
            }
            return CGFloat(m)
        }

        /// Whether any active box color or captured platform background depends on UIKit traits.
        var needsTraits: Bool {
            if backgroundValue.isTraitDependent { return true }
            if background == nil, let pb = platform?.background, ColorRoles.isDynamic(pb) { return true }
            for i in 0..<4 {
                let c = colorValues[i]
                if c.isTraitDependent || (widths[i] > 0 && c == .null) { return true }
            }
            if hasOutline && (outline.color == .null || outline.color.isTraitDependent) { return true }
            if outline.color.isTraitDependent { return true }
            for s in shadows where s.color.isTraitDependent { return true }
            for l in layers {
                for stop in l.stops where stop.color.isTraitDependent { return true }
            }
            for l in maskLayers {
                for stop in l.stops where stop.color.isTraitDependent { return true }
            }
            return false
        }

        /// The corner radius this last gave the view's layer (`nil`: never). A host whose view sets
        /// its layer's radius again on its own layout (NitroUI's container) is told it
        /// (`CssPaint.layerCornerRadius`).
        private(set) var layerCornerRadius: CGFloat?

        /// `overflow-x`: `visible` 0, `hidden` 1, `clip` 2, `scroll` 3.
        private(set) var overflow: UInt16 = 0
        /// `overflow-y`.
        private(set) var overflowY: UInt16 = 0
        /// Whether an axis clips by CSS's computed values: beside `hidden` or `scroll`, a
        /// `visible` axis is `auto` and clips too; only `clip` beside `visible` clips one axis.
        var clipsX: Bool { Self.clipping(overflow, beside: overflowY) }
        var clipsY: Bool { Self.clipping(overflowY, beside: overflow) }

        private static func clipping(_ axis: UInt16, beside other: UInt16) -> Bool {
            if (1...3).contains(axis) { return true }
            return axis == CssOverflow.visible.rawValue && (other == CssOverflow.hidden.rawValue || other == CssOverflow.scroll.rawValue)
        }

        /// `corner-shape: squircle`: the continuous curve through the same radii.
        private(set) var squircle = false
        /// `box-shadow`, the first on top.
        private(set) var shadows: [Shadow] = []
        var shadowPainter: ShadowPainter?
        /// `border-*-style` per side (`LineStyle` codes; `solid` for `null`).
        var borderStyles: [UInt16] = [0, 0, 0, 0]
        var outline = OutlineStyle()
        var outlinePainter: OutlinePainter?
        var hasOutline: Bool { outline.drawn }
        /// `background-image` and `mask-image`.
        var layers: [Layer] = []
        var layersPainter: LayersPainter?
        var maskLayers: [Layer] = []
        var maskPainter: LayersPainter?
        /// `clip-path`.
        var clipPath: ClipPath?
        /// What masks the view's layer: the box's corners, the clip path, the mask.
        let masks = ViewMasks()

        /// Whether the view clips its content: by `overflow` on either axis (the view clips on its
        /// own layer, so one axis clips both),
        /// never by a radius alone, or a view that clips by itself.
        var clips: Bool {
            clipsX || clipsY || platform?.clips == true
        }

        // MARK: Motion

        /// Transitions run on the box's layers: it keeps them, even with no style left, until
        /// they end (`settle`).
        private(set) var inMotion = false
        /// A radius transition runs on shapes: the painter draws the box whatever its radii, so
        /// that one shape animates into another (a layer's `cornerRadius` and the painter's paths
        /// can't animate into each other).
        private(set) var animatesRadius = false
        /// `box-shadow` changes with a transition in this batch.
        private var pendingShadow: TransitionSpec?
        /// A radius longhand changes with a transition in this batch: the radii on screen before
        /// it, the layer's own radius on screen, and whether the layer drew the box.
        private var pendingRadius: (from: [CornerRadius], layerRadius: Any?, wasLayer: Bool, spec: TransitionSpec)?

        /// A running transition of the radii: from the radii on screen when it started to the new
        /// ones, eased, from `begin` (media time, after the delay).
        private struct RadiusMotion {
            var from: [CornerRadius]
            var to: [CornerRadius]
            var begin: CFTimeInterval
            var timing: TransitionTiming
        }

        private var radiusMotion: RadiusMotion?

        /// A running transition of the outline's width or of its offset.
        private struct LengthMotion {
            var from: Double
            var to: Double
            var begin: CFTimeInterval
            var timing: TransitionTiming

            var end: CFTimeInterval { begin + timing.seconds }

            func value(at now: CFTimeInterval) -> Double {
                now >= end ? to : from + (to - from) * timing.progress(now - begin)
            }
        }

        /// By style: `outline-width`, `outline-offset`.
        private var outlineMotion: [UInt16: LengthMotion] = [:]
        /// The outline's width or offset changes with a transition in this batch: the value on
        /// screen before it.
        private var pendingOutline: [UInt16: (from: Double, spec: TransitionSpec)] = [:]
        /// `clip-path` changes with a transition in this batch: the path on screen before it.
        private var pendingClip: (from: CGPath?, spec: TransitionSpec)?

        /// What keyframe animations of the box's drawn styles need it to draw
        /// (`KeyframeRunner.prepareBox`).
        var keyframes = KeyframeDrawing()

        /// A batch with transitions begins: the box keeps its layers until `settle`.
        func beginMotion() { inMotion = true }

        /// The outline's width or offset drawn at media time `now`: a running transition's, else
        /// the model's.
        func outlineOnScreen(_ style: UInt16, at now: CFTimeInterval) -> Double {
            if let m = outlineMotion[style], now < m.end { return m.value(at: now) }
            return style == SID.outlineWidth ? outline.width : outline.offset
        }

        /// `style`, which the box draws itself, is about to change with a transition.
        func willTransition(_ style: UInt16, _ spec: TransitionSpec, view: UIView) {
            if style == SID.boxShadow {
                pendingShadow = spec
            } else if style == SID.outlineWidth || style == SID.outlineOffset {
                var from = outlineOnScreen(style, at: CACurrentMediaTime())
                // An explicit start (`@starting-style`).
                if case .number(let n)? = spec.from { from = Double(n) }
                pendingOutline[style] = (from, spec)
            } else if style == SID.clipPath {
                let layer = clipPath?.layer
                pendingClip = ((layer?.presentation() ?? layer)?.path, spec)
            } else if SID.borderRadius.contains(style) {
                if pendingRadius == nil {
                    pendingRadius = (radiiOnScreen(at: CACurrentMediaTime()), TransitionRunner.onScreen(view.layer, "cornerRadius"),
                                     painter == nil, spec)
                }
                // An explicit start (`@starting-style`).
                if let from = spec.from { pendingRadius?.from[Int(style - SID.borderRadius.lowerBound)] = Self.radius(from) }
            }
        }

        /// The radii drawn at media time `now`: a running transition's, else the model's.
        func radiiOnScreen(at now: CFTimeInterval) -> [CornerRadius] {
            guard let m = radiusMotion, now - m.begin < m.timing.seconds else { return radii }
            return Self.mix(m.from, m.to, m.timing.progress(now - m.begin))
        }

        /// Each corner's radii a share `p` of the way from `a` to `b` (CSS interpolates each value).
        static func mix(_ a: [CornerRadius], _ b: [CornerRadius], _ p: Double) -> [CornerRadius] {
            zip(a, b).map { CornerRadius($0.x + ($1.x - $0.x) * p, $0.y + ($1.y - $0.y) * p) }
        }

        /// After the batch drew the box: the transitions noted before it.
        func runTransitions(_ view: UIView) {
            runRadiusTransition(view)
            let now = CACurrentMediaTime()
            for (style, p) in pendingOutline {
                let to = style == SID.outlineWidth ? outline.width : outline.offset
                guard p.from != to else { continue }
                outlineMotion[style] = LengthMotion(from: p.from, to: to, begin: now + CFTimeInterval(p.spec.delay) / 1000,
                                                    timing: TransitionTiming(p.spec))
            }
            let outlineChanged = !pendingOutline.isEmpty
            pendingOutline = [:]
            // Its ring follows the radii too: drawn again over a radius transition that began.
            if outlineChanged || !outlineMotion.isEmpty { animateOutline(view) }
            if let p = pendingClip {
                pendingClip = nil
                if let layer = clipPath?.layer, let from = p.from {
                    TransitionRunner.animate(layer, key: "path", from: from, to: layer.path, p.spec, velocity: 0)
                }
            }
        }

        /// The outline's ring drawn at each frame of the display from now until its width and its
        /// offset are both at rest, the radii where they are at each moment; Core Animation plays
        /// those paths, and the main thread does nothing more.
        private func animateOutline(_ view: UIView) {
            let now = CACurrentMediaTime()
            outlineMotion = outlineMotion.filter { now < $0.value.end }
            guard let o = outlinePainter else { return }
            let layers = o.shapeLayers.filter { $0.1.paint == .fill }.map(\.0)
            for l in layers { l.removeAnimation(forKey: "css.outline") }
            guard let end = outlineMotion.values.map(\.end).max(), end > now, !layers.isEmpty else { return }
            let duration = end - now
            let rate = max(UIScreen.main.maximumFramesPerSecond, 30)
            let frames = min(max(Int((duration * Double(rate)).rounded(.up)), 1), 600)
            let (w, h) = (Double(view.bounds.width), Double(view.bounds.height))
            let widths = self.widths.map(Double.init)
            let continuous = squircle
            let paths: [CGPath] = (0...frames).map { i in
                let t = now + duration * Double(i) / Double(frames)
                let g = BoxGeometry(width: w, height: h, widths: widths, radii: radiiOnScreen(at: t))
                return Self.outlineRing(g, width: outlineOnScreen(SID.outlineWidth, at: t),
                                        offset: outlineOnScreen(SID.outlineOffset, at: t), continuous: continuous)
            }
            let times = (0...frames).map { NSNumber(value: Double($0) / Double(frames)) }
            for l in layers {
                let a = CAKeyframeAnimation(keyPath: "path")
                a.values = paths
                a.keyTimes = times
                a.calculationMode = .linear
                a.duration = duration
                TransitionRunner.schedule(a, delay: 0, layer: l)
                l.add(a, forKey: "css.outline")
            }
        }

        /// A solid outline's ring `width` wide at `offset` outside the box `g`, in the view's
        /// coordinates; an empty path for no width.
        static func outlineRing(_ g: BoxGeometry, width: Double, offset: Double, continuous: Bool) -> CGPath {
            guard let (origin, og) = OutlinePainter.geometry(g, width: width, offset: offset) else { return CGMutablePath() }
            return BorderPieces.translated(BoxPaths.ring(og, continuous: continuous), by: origin)
        }

        /// The solid outline's layers, each with its path for a box, a width and an offset.
        func outlineLayers() -> [(CAShapeLayer, (BoxGeometry, Double, Double) -> CGPath)] {
            let continuous = squircle
            return (outlinePainter?.shapeLayers ?? []).filter { $0.1.paint == .fill }.map { layer, _ in
                (layer, { g, width, offset in Self.outlineRing(g, width: width, offset: offset, continuous: continuous) })
            }
        }

        private func runRadiusTransition(_ view: UIView) {
            guard let p = pendingRadius else { return }
            pendingRadius = nil
            let to = radii
            guard p.from != to else { return }
            let uniform = { (r: [CornerRadius]) in r.allSatisfy { $0 == r[0] && $0.x == $0.y } }
            if p.wasLayer, painter == nil, !animatesRadius, uniform(p.from), uniform(to) {
                // One layer draws both ends with all four corners alike: its radius animates.
                TransitionRunner.animate(view.layer, key: "cornerRadius", from: p.layerRadius, to: view.layer.cornerRadius, p.spec, velocity: 0)
            } else {
                view.layer.removeAnimation(forKey: "css.cornerRadius")
                if !animatesRadius {
                    // The painter draws the new box; its shapes animate from the old radii.
                    animatesRadius = true
                    applyBox(view)
                }
                animateShape(view, from: p.from, to: to, p.spec)
            }
            radiusMotion = RadiusMotion(from: p.from, to: to, begin: CACurrentMediaTime() + CFTimeInterval(p.spec.delay) / 1000,
                                        timing: TransitionTiming(p.spec))
        }

        /// Everything that follows the box's shape, with its path for a geometry: the background
        /// or the box's mask, each border layer, the shadows and their masks, a solid outline.
        func shapeTargets(_ view: UIView, withShadows: Bool = true, withOutline: Bool = true) -> [ShapeTarget] {
            var out = painter?.shapeTargets(continuous: squircle) ?? []
            if withShadows { out += shadowPainter?.shapeTargets() ?? [] }
            // While its width or offset transitions the outline is drawn by `animateOutline`.
            if withOutline, outlineMotion.isEmpty, let o = outlinePainter, hasOutline {
                let continuous = squircle
                let (width, offset) = (outline.width, outline.offset)
                let side = outline.style == CssLineStyle.auto.rawValue ? CssLineStyle.solid.rawValue : outline.style
                if BorderPieces.isSolid(side) {
                    out += o.shapeLayers.map { layer, _ in
                        ShapeTarget(layer: layer, key: "path") { g in
                            guard let (origin, og) = OutlinePainter.geometry(g, width: width, offset: offset) else { return CGMutablePath() }
                            return BorderPieces.translated(BoxPaths.ring(og, continuous: continuous), by: origin)
                        }
                    }
                }
            }
            return out
        }

        /// Draws the box from radii `from` to `to` as CSS does: at every frame of the display the
        /// radii are interpolated by the transition's easing, the box's geometry is computed from
        /// them — the radii scaled to fit the box, the inner radii, the joins of the border
        /// sides — and every path that follows the shape is drawn from it. Core Animation gets
        /// those paths as key frames, one per display frame, and plays them; the main thread does
        /// nothing more until the next change.
        private func animateShape(_ view: UIView, from: [CornerRadius], to: [CornerRadius], _ t: TransitionSpec) {
            let timing = TransitionTiming(t)
            let duration = timing.seconds
            let targets = shapeTargets(view)
            guard duration > 0, !targets.isEmpty else { return }
            let rate = max(UIScreen.main.maximumFramesPerSecond, 30)
            let frames = min(max(Int((duration * Double(rate)).rounded(.up)), 1), 600)
            let (w, h) = (Double(view.bounds.width), Double(view.bounds.height))
            let widths = self.widths.map(Double.init)
            let geometries = (0...frames).map { i in
                BoxGeometry(width: w, height: h, widths: widths,
                            radii: Self.mix(from, to, timing.progress(duration * Double(i) / Double(frames))))
            }
            let times = (0...frames).map { NSNumber(value: Double($0) / Double(frames)) }
            for target in targets {
                let a = CAKeyframeAnimation(keyPath: target.key)
                a.values = geometries.map(target.path)
                a.keyTimes = times
                a.calculationMode = .linear
                a.duration = duration
                TransitionRunner.schedule(a, delay: t.delay, layer: target.layer)
                target.layer.add(a, forKey: "css.radius")
            }
        }

        /// Ends the transitions of what the box draws itself: the model's box is drawn.
        func cancelTransition(_ style: UInt16, view: UIView) {
            if style == SID.boxShadow {
                shadowPainter?.stopTransitions()
            } else if SID.borderRadius.contains(style) {
                view.layer.removeAnimation(forKey: "css.cornerRadius")
                for target in shapeTargets(view) { target.layer.removeAnimation(forKey: "css.radius") }
                radiusMotion = nil
            } else if style == SID.outlineWidth || style == SID.outlineOffset {
                outlineMotion[style] = nil
                animateOutline(view)
            } else if style == SID.clipPath {
                clipPath?.layer.removeAnimation(forKey: "css.path")
            }
        }

        /// Draws the box again as its styles and its key frames' needs say now.
        func repaint(_ view: UIView) {
            applyBox(view)
            dirty = false
        }

        /// The layers keyframe animations of the drawn styles may animate (their animations are
        /// removed with the others of the view).
        func drawnLayers(_ view: UIView) -> [CALayer] {
            var out = shapeTargets(view).map(\.layer)
            out += shadowPainter?.shadowLayers ?? []
            if let c = clipPath { out.append(c.layer) }
            out += outlinePainter?.shapeLayers.map { $0.0 as CALayer } ?? []
            return out
        }

        /// The transitions of a batch ended (or were replaced): a box that was kept for them is
        /// drawn as its styles say now — by its layer again if the painter stood in for a radius
        /// transition, and not at all when no style is left.
        func settle(_ view: UIView) {
            inMotion = false
            animatesRadius = false
            if let m = radiusMotion, CACurrentMediaTime() - m.begin >= m.timing.seconds { radiusMotion = nil }
            let now = CACurrentMediaTime()
            outlineMotion = outlineMotion.filter { now < $0.value.end }
            guard platform != nil else { return }
            applyBox(view)
            dirty = false
        }

        /// No box style is set: the view shows its own layer.
        var isEmpty: Bool {
            background == nil && widths.allSatisfy { $0 == 0 } && radii.allSatisfy(\.isZero) && shadows.isEmpty
                && layers.isEmpty && !hasOutline && clipPath == nil && maskLayers.isEmpty && overflow == 0 && overflowY == 0
                && !keyframes.any
        }

        /// Applies a box style; `false` if `style` is not one.
        func apply(_ style: UInt16, _ value: StyleValue, to view: UIView) -> Bool {
            guard Self.handles(style) else { return false }
            capturePlatform(view)
            switch style {
            case SID.backgroundColor:
                backgroundValue = value
                background = ColorRoles.color(value)
                let shown = background ?? platform?.background
                if let painter { painter.setBackground(shown, view: view, box: self) } else { showBackground(shown, on: view) }
            case SID.backgroundImage:
                if case .layers(let l) = value { layers = l } else { layers = [] }
            case SID.outlineWidth:
                outline.width = Double(number(value))
            case SID.outlineStyle:
                outline.style = if case .keyword(let k) = value { k } else { CssLineStyle.none.rawValue }
            case SID.outlineColor:
                outline.color = value
            case SID.outlineOffset:
                outline.offset = if case .number(let n) = value { Double(n) } else { 0 }
            case SID.clipPath:
                setClipPath(value)
            case SID.maskImage:
                if case .layers(let l) = value { maskLayers = l } else { maskLayers = [] }
            case SID.overflow:
                if case .keyword(let k) = value { overflow = k } else { overflow = 0 }
            case SID.overflowY:
                if case .keyword(let k) = value { overflowY = k } else { overflowY = 0 }
            case SID.boxShadow:
                if case .shadows(let list) = value { shadows = list } else { shadows = [] }
            case SID.cornerShape:
                if case .keyword(let k) = value { squircle = k == 1 } else { squircle = false }
            default:
                if SID.borderStyle.contains(style) {
                    borderStyles[Int(style - SID.borderStyle.lowerBound)] = if case .keyword(let k) = value { k } else { CssLineStyle.solid.rawValue }
                } else if SID.borderWidth.contains(style) {
                    widths[Int(style - SID.borderWidth.lowerBound)] = number(value)
                } else if SID.borderColor.contains(style) {
                    colorValues[Int(style - SID.borderColor.lowerBound)] = value
                } else if SID.borderRadius.contains(style) {
                    radii[Int(style - SID.borderRadius.lowerBound)] = Self.radius(value)
                }
            }
            dirty = true
            return true
        }

        /// Keeps the view's own layer before the box first changes it.
        func capturePlatform(_ view: UIView) {
            if platform == nil {
                platform = PlatformBox(view)
                masks.platformMask = platform?.mask
            }
        }

        /// Draws the box again as its styles say (after `visibility: hidden` took its drawing away).
        func redraw(_ view: UIView) {
            guard platform != nil else { return }
            applyBox(view)
            dirty = false
        }

        /// Borders and corners are drawn once per batch, after all their longhands arrived: a
        /// half-applied set of sides is not a box CSS would draw.
        func finish(_ view: UIView) {
            if dirty { applyBox(view) }
            dirty = false
        }

        /// The view's size changed: a painted box, its masks and radii that may not fit follow its
        /// bounds.
        func boundsChanged(_ view: UIView) {
            guard platform != nil, needsBounds, view.bounds.size != paintedSize else { return }
            if painter == nil && shadowPainter == nil && layersPainter == nil && outlinePainter == nil && maskPainter == nil
                && clipPath == nil && layerDrawable && !inMotion && !keyframes.any && !animatesRadius && largestRadius > 0
            {
                let newR: CGFloat = view.bounds.width > 0 && view.bounds.height > 0
                    ? BoxGeometry.fittedUniformRadius(radii, width: Double(view.bounds.width), height: Double(view.bounds.height))
                    : largestRadius
                if newR == layerCornerRadius {
                    paintedSize = view.bounds.size
                    return
                }
            }
            applyBox(view)
            dirty = false
        }

        /// Whether the box's drawing depends on the view's size.
        var needsBounds: Bool {
            painter != nil || largestRadius > 0 || shadowPainter != nil || layersPainter != nil || outlinePainter != nil
                || maskPainter != nil
        }

        private func number(_ v: StyleValue) -> CGFloat {
            if case .number(let n) = v { CGFloat(max(n, 0)) } else { 0 }
        }

        /// A used radius: one length, or the horizontal and vertical ones.
        static func radius(_ v: StyleValue) -> CornerRadius {
            switch v {
            case .number(let n): CornerRadius(Double(max(n, 0)))
            case .pair(let a, let b): CornerRadius(Double(a), Double(b))
            default: .zero
            }
        }

        /// One `CALayer` draws it: equal widths (and colors, if there is a border), and every
        /// rounded corner with the same circular radius (`maskedCorners` squares the others).
        var layerDrawable: Bool {
            if animatesRadius || keyframes.shape { return false }
            let w0 = widths[0]
            let bordered = w0 > 0 || widths[1] > 0 || widths[2] > 0 || widths[3] > 0
            if bordered {
                if widths[1] != w0 || widths[2] != w0 || widths[3] != w0 { return false }
                let c0 = colorValues[0]
                if !colorValues[1].isSameColor(as: c0) || !colorValues[2].isSameColor(as: c0) || !colorValues[3].isSameColor(as: c0) {
                    return false
                }
                for i in 0..<4 where widths[i] > 0 && !BorderPieces.isSolid(borderStyles[i]) {
                    return false
                }
            }
            // A view that clips its own content with an outline: its mask lets the outline through.
            if hasOutline && clips { return false }
            var first: CornerRadius?
            for i in 0..<4 {
                let r = radii[i]
                if r.isZero { continue }
                if r.x != r.y { return false }
                if let f = first {
                    if r != f { return false }
                } else {
                    first = r
                }
            }
            return true
        }

        // MARK: Drawing

        private func applyBox(_ view: UIView) {
            // With no style left the view's own layer comes back; not while transitions still run
            // on the box's layers (the last style animates to the view's own value).
            guard !isEmpty || inMotion else {
                restorePlatform(view)
                return
            }
            capturePlatform(view)
            var cachedGeometry: BoxGeometry?
            func getGeometry() -> BoxGeometry {
                if let g = cachedGeometry { return g }
                let g = BoxGeometry(
                    width: Double(view.bounds.width), height: Double(view.bounds.height),
                    widths: [Double(widths[0]), Double(widths[1]), Double(widths[2]), Double(widths[3])], radii: radii)
                cachedGeometry = g
                return g
            }
            let outerShadows = shadows.contains { !$0.inset }
            let clipsOwn = clips
            paintedSize = view.bounds.size
            // Once per pass: nothing below changes what it reads.
            let oneLayer = layerDrawable
            if oneLayer {
                if let p = painter {
                    p.remove(from: view)
                    painter = nil
                }
                showBackground(background ?? platform?.background, on: view)
                applyLayerBorder(view)
                applyLayerRadius(view, clips: clipsOwn)
            } else {
                view.layer.borderWidth = 0
                view.layer.cornerRadius = 0
                layerCornerRadius = 0
                view.clipsToBounds = false
                let p = painter ?? BoxPainter()
                if painter == nil {
                    painter = p
                    showBackground(nil, on: view)
                }
                // A view that draws its content in its own layer (a label's text, an image) would
                // have it covered by a background layer: its own background goes under a mask.
                let ownContent = view is UILabel || view is UIImageView
                p.paint(view, box: self, geometry: getGeometry(), colors: colors.map { $0 ?? .label },
                        background: background ?? platform?.background, masked: clipsOwn || ownContent,
                        bottom: outerShadows ? 1 : 0, continuous: squircle, styles: borderStyles)
            }
            // A transition to no shadow fades the ones there are: their layers stay, transparent,
            // until `settle`.
            if let slots = keyframes.shadows {
                // A layer for every shadow a key frame has: the ones the box has not are drawn
                // transparent.
                let s = shadowPainter ?? ShadowPainter()
                shadowPainter = s
                s.update(view, geometry: getGeometry(), shadows: slots.slots, boxLayers: painter?.layerCount ?? 0, continuous: squircle,
                         transparent: slots.transparent, reach: slots.reach)
            } else if shadows.isEmpty && (pendingShadow == nil || shadowPainter == nil) {
                shadowPainter?.remove()
                shadowPainter = nil
            } else {
                let s = shadowPainter ?? ShadowPainter()
                shadowPainter = s
                s.update(view, geometry: getGeometry(), shadows: shadows, boxLayers: painter?.layerCount ?? 0, continuous: squircle,
                         transition: pendingShadow)
            }
            pendingShadow = nil
            paintEffects(view, geometry: getGeometry)
            if view is UIScrollView {
                ScrollBox.sync(
                    view, borders: widths,
                    paintsLayers: !oneLayer || !shadows.isEmpty || !layers.isEmpty || hasOutline || clipPath != nil
                        || !maskLayers.isEmpty)
            }
        }

        /// Every box style is `null` again: the box's layers go and the view's own come back.
        private func restorePlatform(_ view: UIView) {
            guard let p = platform else { return }
            if view is UIScrollView { ScrollBox.sync(view, borders: [0, 0, 0, 0], paintsLayers: false) }
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            defer { CATransaction.commit() }
            painter?.remove(from: view)
            painter = nil
            shadowPainter?.remove()
            shadowPainter = nil
            layersPainter?.container.removeFromSuperlayer()
            layersPainter = nil
            maskPainter = nil
            outlinePainter?.remove()
            outlinePainter = nil
            masks.box = nil
            masks.boxUnion = nil
            masks.clip = nil
            masks.image = nil
            masks.apply(view)
            let l = view.layer
            l.borderWidth = p.borderWidth
            l.borderColor = p.borderColor
            l.cornerRadius = p.cornerRadius
            l.maskedCorners = p.maskedCorners
            l.cornerCurve = p.cornerCurve
            view.clipsToBounds = p.clips
            // Only when it differs: setting it may undo more of the view's own drawing (NitroUI's
            // `NativeContainerView` drops its gradient layer on a new `backgroundColor`).
            if view.backgroundColor != p.background { view.backgroundColor = p.background }
            platform = nil
            masks.platformMask = nil
            paintedSize = .zero
        }

        /// Re-asserts this box's authoritative `backgroundColor` and `clipsToBounds` on the host
        /// `view` after a framework update (such as React Native's `[super updateProps:]`) without
        /// creating/removing layers or triggering animations.
        func reconcileHostLayer(_ view: UIView) {
            if let painter {
                showBackground(painter.masked ? (background ?? platform?.background) : nil, on: view)
                if view.clipsToBounds { view.clipsToBounds = false }
            } else if !isEmpty || inMotion {
                showBackground(background ?? platform?.background, on: view)
                let maxR = largestRadius
                let roundsOwn = view is UILabel && background != nil && maxR > 0 && !shadows.contains { !$0.inset }
                let targetClips = clips || roundsOwn
                if view.clipsToBounds != targetClips { view.clipsToBounds = targetClips }
            } else {
                showBackground(platform?.background, on: view)
                let targetClips = platform?.clips ?? false
                if view.clipsToBounds != targetClips { view.clipsToBounds = targetClips }
            }
        }

        /// The box's background on the view. A label keeps a background of its own, never `nil`:
        /// a `UILabel` without one is filled with black on iOS 27 (seen on NitroUI's label, whose
        /// own is clear), and a color put on its layer behind its back is lost at its next
        /// display. (A label's background put on its layer gave black here, with every box
        /// style.)
        func showBackground(_ color: UIColor?, on view: UIView) {
            if let label = view as? UILabel {
                let shown = color ?? .clear
                if label.backgroundColor != shown { label.backgroundColor = shown }
            } else if view.backgroundColor != color {
                view.backgroundColor = color
            }
        }

        private func applyLayerBorder(_ view: UIView) {
            let width = widths.max() ?? 0
            guard width > 0 else {
                // No border of the author's: the view's own.
                view.layer.borderWidth = platform?.borderWidth ?? 0
                view.layer.borderColor = platform?.borderColor
                return
            }
            let color = colors.first { $0 != nil } ?? nil
            view.layer.borderWidth = width
            view.layer.borderColor = (color ?? .label).resolvedColor(with: view.traitCollection).cgColor
        }

        private func applyLayerRadius(_ view: UIView, clips: Bool) {
            // A label draws its background into its own contents, which the layer's corner radius
            // rounds only when the layer clips: a rounded label with a background clips to its
            // box (not one with a shadow outside it, which the clip would cut).
            let maxR = largestRadius
            let roundsOwn = view is UILabel && background != nil && maxR > 0 && !shadows.contains { !$0.inset }
            view.clipsToBounds = clips || roundsOwn
            guard maxR > 0 else {
                // No radius of the author's: the view's own corners.
                if let p = platform {
                    view.layer.cornerRadius = p.cornerRadius
                    view.layer.maskedCorners = p.maskedCorners
                    view.layer.cornerCurve = p.cornerCurve
                    if layerCornerRadius != nil { layerCornerRadius = p.cornerRadius }
                }
                return
            }
            // Radii that don't fit the box scale down as CSS says (the engine sends used radii;
            // this keeps a stale one from drawing a square, which `CALayer` does with a huge radius).
            let r: CGFloat = view.bounds.width > 0 && view.bounds.height > 0
                ? BoxGeometry.fittedUniformRadius(radii, width: Double(view.bounds.width), height: Double(view.bounds.height))
                : maxR
            // CSS's `corner-shape: round`, the default: circular arcs; `squircle` is the
            // platform's continuous curve.
            view.layer.cornerCurve = squircle ? .continuous : .circular
            view.layer.cornerRadius = r
            layerCornerRadius = r
            // Order of the longhands: top-left, top-right, bottom-right, bottom-left.
            var mask: CACornerMask = []
            if !radii[0].isZero { mask.insert(.layerMinXMinYCorner) }
            if !radii[1].isZero { mask.insert(.layerMaxXMinYCorner) }
            if !radii[2].isZero { mask.insert(.layerMaxXMaxYCorner) }
            if !radii[3].isZero { mask.insert(.layerMinXMaxYCorner) }
            view.layer.maskedCorners = r > 0 ? mask : [.layerMinXMinYCorner, .layerMaxXMinYCorner, .layerMaxXMaxYCorner, .layerMinXMaxYCorner]
        }

        /// The layers a transition of `style` animates, with their key paths: the view's own
        /// layer while it draws the box, the painter's layers otherwise.
        func animatedLayers(_ style: UInt16, view: UIView) -> [(CALayer, String)] {
            if style == SID.outlineColor { return outlinePainter?.colorLayers ?? [] }
            guard let painter else {
                return TransitionRunner.keyPath(style).map { [(view.layer, $0)] } ?? []
            }
            return painter.animatedLayers(style, view: view)
        }

        /// A `CGColor` doesn't follow light/dark: resolve again when the traits change.
        func resolveColors(_ view: UIView) {
            guard platform != nil else { return }
            shadowPainter?.resolveColors(view)
            outlinePainter?.resolveColors(view)
            // The stops' colors are resolved for the traits: the layers are drawn again.
            if layersPainter != nil || maskPainter != nil { paintLayers(view) }
            if let p = painter {
                p.resolveColors(view)
            } else if widths.contains(where: { $0 > 0 }) {
                let c = colors.first { $0 != nil } ?? nil
                view.layer.borderColor = (c ?? .label).resolvedColor(with: view.traitCollection).cgColor
            }

        }

        // MARK: Effects (BoxEffects.swift)

        /// `clip-path`: the path at once.
        private func setClipPath(_ value: StyleValue) {
            guard case .path(let v) = value, !v.commands.isEmpty else {
                if keyframes.clip { clipPath?.setEverything() } else { clipPath = nil }
                return
            }
            let c = clipPath ?? ClipPath()
            c.set(v)
            clipPath = c
        }

        /// Everything of the box past its background, border and shadows, for `geometry`.
        func paintEffects(_ view: UIView, geometry: () -> BoxGeometry) {
            if !layers.isEmpty || !maskLayers.isEmpty || layersPainter != nil || maskPainter != nil {
                paintLayers(view, geometry: geometry())
            }
            // An outline with a style and no width yet (or no longer) keeps its ring's layer
            // while its width animates: a transition in this batch or still running, key frames.
            let styled = outline.style != CssLineStyle.none.rawValue && outline.style != CssLineStyle.hidden.rawValue
            let keep = styled && (keyframes.outline || !pendingOutline.isEmpty || !outlineMotion.isEmpty)
            if hasOutline || keep {
                let o = outlinePainter ?? OutlinePainter()
                outlinePainter = o
                o.update(view, geometry: geometry(), width: outline.width, offset: outline.offset, style: outline.style,
                         color: outline.resolvedColor, continuous: squircle, keep: keep)
            } else if let o = outlinePainter {
                o.remove()
                outlinePainter = nil
            }
            // `clip-path: none` is a path too while key frames animate it: everything.
            if keyframes.clip, clipPath == nil {
                clipPath = ClipPath()
                clipPath?.setEverything()
            } else if !keyframes.clip, clipPath?.isEverything == true {
                clipPath = nil
            }
            // The masks: the box's corners (with the outline's ring), the clip path, the mask image.
            masks.box = painter?.masked == true ? painter?.clipMask : nil
            masks.boxUnion = masks.box != nil ? outlinePainter?.ring : nil
            masks.clip = clipPath?.layer
            masks.image = maskPainter?.container
            masks.apply(view)
            orderDecorations(view)
        }

        /// The background and mask layers, drawn again (a change, a new size, a theme switch).
        func paintLayers(_ view: UIView, geometry: BoxGeometry? = nil) {
            guard !layers.isEmpty || !maskLayers.isEmpty || layersPainter != nil || maskPainter != nil else { return }
            let g = geometry ?? BoxGeometry(width: Double(view.bounds.width), height: Double(view.bounds.height),
                                            widths: [Double(widths[0]), Double(widths[1]), Double(widths[2]), Double(widths[3])], radii: radii)
            // The content box of `background-clip: content-box` is the padding box: the used
            // padding of a view isn't known here.
            let boxes = LayerBoxes(geometry: g, padding: .zero, continuous: squircle)
            let traits = view.traitCollection
            let scale = max(traits.displayScale, 1)
            if layers.isEmpty {
                layersPainter?.container.removeFromSuperlayer()
                layersPainter = nil
            } else {
                let p = layersPainter ?? LayersPainter(mask: false)
                layersPainter = p
                p.update(layers, boxes: boxes, traits: traits, scale: scale, glyphs: nil, view: view, diagnose: CssPaint.report)
                if p.container.superlayer !== view.layer { view.layer.addSublayer(p.container) }
            }
            if maskLayers.isEmpty {
                maskPainter = nil
            } else {
                let p = maskPainter ?? LayersPainter(mask: true)
                maskPainter = p
                // A mask's boxes start at the border box (CSS Masking 1): the engine's tiles say so.
                p.update(maskLayers, boxes: boxes, traits: traits, scale: scale, glyphs: nil, view: view, diagnose: CssPaint.report)
            }
            if geometry == nil {
                masks.image = maskPainter?.container
                masks.apply(view)
                orderDecorations(view)
            }
        }

        /// The box's own layers at the bottom of the view's layer, in CSS's order: the outer
        /// shadows, the background, the background layers, the border and the inset shadows; the
        /// view's content and children above them (the outline sits on top by its `zPosition`).
        func orderDecorations(_ view: UIView) {
            guard painter != nil || shadowPainter != nil || layersPainter != nil else { return }
            // A view that clips its children: CSS clips them to the padding box with the inner radii (CSS Overflow 3
            // §3), so a child never covers the border. NitroUI's view clips at its outer edge and owns its subviews
            // (no inner clip view): the border's layers go above the children instead (below the outline), which
            // shows the same wherever the border is opaque. SHORTCUT: a translucent border over a clipped child
            // shows the child through it, where CSS shows what is behind the view.
            let above = clips
            for l in painter?.borders ?? [] {
                let z: CGFloat = above ? 999 : 0
                if l.zPosition != z { l.zPosition = z }
            }
            let wanted: [CALayer] = [shadowPainter?.outer, painter?.background, layersPainter?.container].compactMap { $0 }
                + (painter?.borders ?? []) + [shadowPainter?.inner].compactMap { $0 }
            guard !wanted.isEmpty, let subs = view.layer.sublayers else { return }
            if wanted.indices.allSatisfy({ $0 < subs.count && subs[$0] === wanted[$0] }) { return }
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            for l in wanted { l.removeFromSuperlayer() }
            for (k, l) in wanted.enumerated() { view.layer.insertSublayer(l, at: UInt32(k)) }
            CATransaction.commit()
        }
    }

    /// What keyframe animations of the drawn styles need the box to draw.
    struct KeyframeDrawing: Equatable {
        /// A radius animates: the painter draws the box whatever its radii.
        var shape = false
        /// The outline's width or offset animates: its ring's layer stays at no width.
        var outline = false
        /// `box-shadow` animates: a layer for each shadow of every key frame.
        var shadows: ShadowSlots?
        /// `clip-path` animates: `none` is drawn as a path too.
        var clip = false

        var any: Bool { shape || outline || shadows != nil || clip }
    }

    /// A layer property that follows the box's shape: its value for a geometry.
    struct ShapeTarget {
        let layer: CALayer
        let key: String
        let path: (BoxGeometry) -> CGPath
    }

    /// Draws a box with shape layers at the bottom of the view's layer, under its content and its
    /// children: the background (a shape layer; or, when the view is masked to its box, the view's
    /// own background under the mask), and the border: the sides in `solid` in one layer per side
    /// color, the sides meeting along the corner diagonals as in CSS (`BoxGeometry`), and each side
    /// in another style in the layers of its pieces (`BorderPieces`).
    @MainActor
    final class BoxPainter {
        private let backgroundLayer = CAShapeLayer()
        /// Border layers: the solid ones by side color, in side order of their first side, then the
        /// pieces of the sides in other styles.
        private var sideLayers: [CAShapeLayer] = []
        private var pieces: [BorderPiece] = []
        /// The box's shape while the view is masked to it (`ViewMasks` puts it on the view).
        private(set) var clipMask: CAShapeLayer?
        private var backgroundColor: UIColor?
        /// The view's own background shows under a mask of the box (else a background layer).
        private(set) var masked = false

        init() {
            backgroundLayer.name = "css.box.background"
        }

        /// The painter's layers in the view's layer (the inset shadows go above them).
        var layerCount: Int { (backgroundLayer.superlayer != nil ? 1 : 0) + sideLayers.count }

        /// The background layer while it is drawn (not under a mask).
        var background: CALayer? { backgroundLayer.superlayer != nil ? backgroundLayer : nil }
        /// The border layers, bottom first.
        var borders: [CALayer] { sideLayers }

        func paint(_ view: UIView, box: BoxStyle, geometry g: BoxGeometry, colors: [UIColor], background: UIColor?, masked: Bool,
                   bottom: Int = 0, continuous: Bool = false, styles: [UInt16] = [0, 0, 0, 0]) {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            defer { CATransaction.commit() }
            self.masked = masked
            backgroundColor = background
            let outer = BoxPaths.rect(x: 0, y: 0, width: g.width, height: g.height, radii: g.radii, continuous: continuous)
            // The background: under a mask the view's own color is clipped by it (`ViewMasks`).
            if masked {
                let mask = clipMask ?? CAShapeLayer()
                mask.path = outer
                clipMask = mask
                backgroundLayer.removeFromSuperlayer()
                box.showBackground(background, on: view)
            } else {
                clipMask = nil
                box.showBackground(nil, on: view)
                backgroundLayer.path = outer
                if view.layer.sublayers?.firstIndex(of: backgroundLayer) != bottom {
                    backgroundLayer.removeFromSuperlayer()
                    view.layer.insertSublayer(backgroundLayer, at: UInt32(bottom))
                }
            }
            // The border: the ring between the outer and the inner edge, per color; the sides of a
            // color as their own outlines (`BoxPaths.sides`); the other styles by their pieces.
            var groups: [(color: UIColor, sides: [BoxGeometry.Side])] = []
            var styled: [BoxGeometry.Side] = []
            for side in BoxGeometry.Side.allCases where g.widths[side.rawValue] > 0 {
                if !BorderPieces.isSolid(styles[side.rawValue]) {
                    styled.append(side)
                    continue
                }
                let c = colors[side.rawValue]
                if let k = groups.firstIndex(where: { $0.color.isEqual(c) }) { groups[k].sides.append(side) } else { groups.append((c, [side])) }
            }
            pieces = groups.map { group in
                let sides: [BoxGeometry.Side]? = group.sides.count == 4 ? nil : group.sides
                return BorderPiece(path: { Self.borderPath($0, sides: sides, continuous: continuous) }, paint: .fill, color: group.color)
            } + BorderPieces.pieces(g, styles: styles, colors: colors, sides: styled, continuous: continuous)
            while sideLayers.count > pieces.count { sideLayers.removeLast().removeFromSuperlayer() }
            while sideLayers.count < pieces.count {
                let l = CAShapeLayer()
                l.name = "css.box.border"
                sideLayers.append(l)
            }
            let base = bottom + (backgroundLayer.superlayer === view.layer ? 1 : 0)
            for (k, piece) in pieces.enumerated() {
                let l = sideLayers[k]
                BorderPainting.configure(l, piece, geometry: g)
                if l.superlayer !== view.layer || view.layer.sublayers?.firstIndex(of: l) != base + k {
                    l.removeFromSuperlayer()
                    view.layer.insertSublayer(l, at: UInt32(base + k))
                }
            }
            resolveColors(view)
        }

        func setBackground(_ color: UIColor?, view: UIView, box: BoxStyle) {
            backgroundColor = color
            if masked { box.showBackground(color, on: view) } else { resolveColors(view) }
        }

        /// Fills from the dynamic colors for the view's traits (on a trait change too).
        func resolveColors(_ view: UIView) {
            let t = view.traitCollection
            backgroundLayer.fillColor = (backgroundColor ?? .clear).resolvedColor(with: t).cgColor
            for (l, p) in zip(sideLayers, pieces) { BorderPainting.resolve(l, p, traits: t) }
        }

        func remove(from view: UIView) {
            backgroundLayer.removeFromSuperlayer()
            for l in sideLayers { l.removeFromSuperlayer() }
            sideLayers = []
            pieces = []
            clipMask = nil
        }

        /// The layers whose path follows the box's shape, each with its path for a geometry.
        func shapeTargets(continuous: Bool) -> [ShapeTarget] {
            var out: [ShapeTarget] = []
            if masked, let m = clipMask {
                out.append(ShapeTarget(layer: m, key: "path") { BoxPaths.outer($0, continuous: continuous) })
            } else if backgroundLayer.superlayer != nil {
                out.append(ShapeTarget(layer: backgroundLayer, key: "path") { BoxPaths.outer($0, continuous: continuous) })
            }
            for (l, p) in zip(sideLayers, pieces) {
                out.append(ShapeTarget(layer: l, key: "path", path: p.path))
            }
            return out
        }

        /// The layers whose properties a transition of `style` animates.
        func animatedLayers(_ style: UInt16, view: UIView) -> [(CALayer, String)] {
            if style == SID.backgroundColor {
                return masked ? [(view.layer, "backgroundColor")] : [(backgroundLayer, "fillColor")]
            }
            if SID.borderColor.contains(style) {
                return zip(sideLayers, pieces).map { ($0, $1.paint == .fill ? "fillColor" : "strokeColor") }
            }
            return TransitionRunner.keyPath(style).map { [(view.layer, $0)] } ?? []
        }

        /// The border a layer fills: the whole ring for `nil`, else those sides.
        static func borderPath(_ g: BoxGeometry, sides: [BoxGeometry.Side]?, continuous: Bool) -> CGPath {
            if let sides { BoxPaths.sides(g, sides, continuous: continuous) } else { BoxPaths.ring(g, continuous: continuous) }
        }
    }
}
