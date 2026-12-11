// The painting of CSS on NitroUI's views: the engine computes each view's visual styles and sends
// the changes as wire values (`WireValues.swift`); this applies them to the view's UIKit properties
// and layers.
//
// A view nothing styles is never touched: the per-view state (`ViewPaint`) is made by the first
// record for the view. Each part keeps what the view had before the CSS first changed it
// (`platform`), and a style back to `null` puts that back.

internal import ObjectiveC
internal import UIKit

enum CssPaint {
    // The entry points are called synchronously on the main thread, as NitroUI calls its views
    // (not from `@MainActor` code): they assert it and run main-actor isolated.

    /// Applies a batch of records (`[style id][value]…`, `readRecords`) to a view. Returns whether
    /// the view is a label whose text metrics changed (its layout node must be measured again).
    @discardableResult
    static func apply(records: UnsafeRawBufferPointer, to view: UIView) -> Bool {
        let (records, error) = readRecords(records)
        if let error { report("a batch stopped at \(error) after \(records.count) records") }
        guard !records.isEmpty else { return false }
        return MainActor.assumeIsolated { ViewPaint.of(view).apply(records, to: view) }
    }

    /// Applies a batch of records and returns the view's `ViewPaint` (for `PaintBridge` to sync
    /// host properties in one lookup instead of repeating associated-object lookups).
    @MainActor
    static func applyAndReturn(records: UnsafeRawBufferPointer, to view: UIView) -> ViewPaint? {
        let (parsed, error) = readRecords(records)
        if let error { report("a batch stopped at \(error) after \(parsed.count) records") }
        guard !parsed.isEmpty else { return nil }
        let paint = ViewPaint.of(view)
        _ = paint.apply(parsed, to: view)
        return paint
    }

    /// Sets or removes (`nil`) inline values of a view of ours (`HybridCssView`): its `style` prop's box values, drawn
    /// by the painter over the view's CSS (`ViewPaint.inline`).
    static func setInline(_ changes: [(UInt16, StyleValue?)], on view: UIView) {
        MainActor.assumeIsolated { ViewPaint.of(view).setInline(changes, view: view) }
    }

    /// Takes a view's motion records (`readMotion`): the transitions of the paint batch that
    /// follows, cancelled transitions, its keyframe animations.
    static func motion(records: UnsafeRawBufferPointer, to view: UIView) {
        let records = readMotion(records)
        guard !records.isEmpty else { return }
        MainActor.assumeIsolated { ViewPaint.of(view).motion(records, view: view) }
    }

    /// The view got a new size: redraw size-dependent paint (borders, radii, shadows drawn by
    /// layers, gradients, masks, a transform origin away from the center).
    static func resized(_ view: UIView) {
        MainActor.assumeIsolated { _ = resizedAndReturn(view) }
    }

    /// Resizes size-dependent paint and returns the existing `ViewPaint` if any.
    @MainActor
    static func resizedAndReturn(_ view: UIView) -> ViewPaint? {
        if MotionStats.on { MotionStats.resized += 1 }
        guard let paint = ViewPaint.existing(view) else { return nil }
        paint.resized(view)
        return paint
    }

    /// NitroUI set a text field's placeholder again: its `::placeholder` styles go back on.
    static func reapplyPlaceholder(_ view: UIView) {
        MainActor.assumeIsolated { ViewPaint.existing(view)?.placeholder?.apply(view) }
    }

    /// NitroUI set a label's text or font again: re-apply the CSS text styles over it.
    static func reapplyText(_ label: UILabel) {
        MainActor.assumeIsolated {
            guard let paint = ViewPaint.existing(label), let text = paint.text else { return }
            text.platformChanged(label)
            text.apply(label)
            paint.updateDecorations(label)
            // A color transition shows the text through a mask of it: of the new text now.
            TextColor.refresh(label, paint: paint)
            TextColor.refreshDecoration(label, paint: paint)
        }
    }

    /// The view's appearance changed (light/dark, contrast, Dynamic Type): colors resolved into
    /// `CGColor`s and fonts of text styles are made again. On iOS 17 and later every painted view
    /// observes its own traits; before iOS 17 the host calls this (UIKit has no trait observation
    /// from outside a view's class there).
    static func traitsChanged(_ view: UIView) {
        MainActor.assumeIsolated { ViewPaint.existing(view)?.traitsChanged(view) }
    }

    /// Whether a label's text takes touches for its runs (a nested text can be pressed, or a rule reads `:active`
    /// on one): the engine's word, in the label's runs value.
    static func textTakesTouches(_ label: UILabel) -> Bool {
        MainActor.assumeIsolated { ViewPaint.existing(label)?.text?.runs?.takesTouches ?? false }
    }

    /// The character of a label's source string that the character `shown` of its shown string comes from.
    static func sourceOffset(_ label: UILabel, shown: Int) -> Int {
        MainActor.assumeIsolated { ViewPaint.existing(label)?.text?.sourceOffset(shown: shown) ?? shown }
    }

    /// The corner radius the paint last gave the view's layer; `nil` when it never set one.
    static func layerCornerRadius(_ view: UIView) -> CGFloat? {
        MainActor.assumeIsolated { ViewPaint.existing(view)?.box?.layerCornerRadius }
    }

    /// The view's CSS `object-fit` keyword (`CssObjectFit`): `.some(nil)` when the CSS set it
    /// and no longer does; `nil` when the CSS never set it.
    static func objectFit(_ view: UIView) -> UInt16?? {
        MainActor.assumeIsolated {
            guard let paint = ViewPaint.existing(view), paint.objectFitTouched else { return nil }
            return .some(paint.objectFit)
        }
    }

    /// The label's CSS `text-align` and `direction` state for `PaintBridge.syncTextAlign`.
    static func textAlignState(_ label: UILabel) -> (align: UInt16?, alignTouched: Bool, direction: CssDirection?, directionTouched: Bool, syncedForDirection: Bool)? {
        MainActor.assumeIsolated {
            guard let text = ViewPaint.existing(label)?.text, text.alignTouched || text.directionTouched else { return nil }
            let align: UInt16? = if case .keyword(let k)? = text.align { k } else { nil }
            return (align, text.alignTouched, text.direction, text.directionTouched, text.syncedAlignForDirection)
        }
    }

    static func setSyncedAlignForDirection(_ label: UILabel, _ on: Bool) {
        MainActor.assumeIsolated {
            ViewPaint.existing(label)?.text?.syncedAlignForDirection = on
        }
    }

    /// A problem worth a developer's attention, once per message (debug builds only).
    static func report(_ message: String) {
        #if DEBUG
        Reported.once(message)
        #endif
    }

    private enum Reported {
        nonisolated(unsafe) static var seen: Set<String> = []
        static let lock = NSLock()

        static func once(_ message: String) {
            lock.lock()
            let new = seen.insert(message).inserted
            lock.unlock()
            if new { print("[nucss] paint: \(message)") }
        }
    }
}

extension CssPaint {
    /// The CSS paint of one view, kept on it as an associated object.
    @MainActor
    final class ViewPaint {
        private static var key: UInt8 = 0

        /// The view's paint, made on first use.
        static func of(_ view: UIView) -> ViewPaint {
            if let v = view as? any CssPaintView {
                if let p = v.viewPaint { return p }
                let p = ViewPaint()
                v.viewPaint = p
                return p
            }
            if let p = objc_getAssociatedObject(view, &key) as? ViewPaint { return p }
            let p = ViewPaint()
            objc_setAssociatedObject(view, &key, p, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
            return p
        }

        static func existing(_ view: UIView) -> ViewPaint? {
            if let v = view as? any CssPaintView { return v.viewPaint }
            return objc_getAssociatedObject(view, &key) as? ViewPaint
        }

        /// Made by the first box style.
        private(set) var box: BoxStyle?
        /// A text field's `::placeholder` (style 194).
        private(set) var placeholder: PlaceholderStyle?
        /// Made by the first text style of a label.
        fileprivate(set) var text: LabelText?
        private(set) var effects: ViewEffects?
        private var transform = ViewTransform()
        /// The view's own transforms before the first transform style.
        private var platformTransform: (own: CATransform3D, sublayer: CATransform3D)?
        /// While the view is turned in 3D: its layer's moves, which change the perspective its
        /// parent gives it (`parentPerspective`).
        private var moves: NSKeyValueObservation?
        /// The view's rank among its siblings (`-nuc-stack`; `nil`: tree order), read by `Stacking`.
        var stackRank: Int32?
        /// How the view takes presses (`-nuc-hit` bits: 1 not itself, 2 nor its subtree).
        private(set) var hit: Int32 = 0
        /// `visibility: hidden` (or `collapse`): the view draws nothing of its own (Visibility.swift).
        private(set) var hidden = false
        private var concealment: Concealment?
        /// `opacity` (`nil`: the view's own alpha).
        private var opacity: CGFloat?
        /// The view's own `isUserInteractionEnabled` before standalone `-nuc-hit` fallback blocked it.
        private var platformUserInteractionEnabled: Bool?
        /// The view's own alpha before the first `opacity` or `filter: opacity()`.
        private var platformAlpha: CGFloat?
        /// The view's own `overrideUserInterfaceStyle` before the first `color-scheme`.
        private var platformScheme: UIUserInterfaceStyle?
        /// A text field's own `semanticContentAttribute` and `textAlignment` before the first CSS `direction`.
        private var platformFieldDirection: (semantic: UISemanticContentAttribute, alignment: NSTextAlignment, touchedAlignment: Bool)?
        /// Whether a scroll view's CSS `direction` is `rtl`.
        private var scrollRtl = false
        private(set) var observesTraits = false
        /// `object-fit` (`CssObjectFit`); the host applies it through its image view's own
        /// prop (`CssPaint.objectFit`). `nil`: not declared.
        private(set) var objectFit: UInt16?
        /// The CSS set or set `object-fit`.
        private(set) var objectFitTouched = false

        /// The view's transform styles (the model: what the layer's matrices were made from).
        var transformStyles: ViewTransform { transform }
        /// The transitions the engine announced for the paint batch that follows, by style.
        private var announced: [UInt16: TransitionSpec] = [:]

        /// The inline values of a view (its React `style` prop's visual values), drawn by this
        /// single painter alongside CSS styles. `InlineCascade` tracks active inline values and
        /// `!important` CSS overrides so normal CSS `.null` resets never erase inline visuals while
        /// `!important` CSS wins over inline and cleanly restores inline when removed.
        private var inlineCascade = InlineCascade()
        var inline: [UInt16: StyleValue] { inlineCascade.values }

        /// Sets (a value) or removes (`nil`) inline values and draws them; a removed one draws as
        /// `null` (unless currently overridden by `!important` CSS) until the next CSS batch brings
        /// a CSS value back.
        func setInline(_ changes: [(UInt16, StyleValue?)], view: UIView) {
            let records = inlineCascade.applyInlineChanges(changes)
            guard !records.isEmpty else { return }
            UIView.performWithoutAnimation { _ = applyNow(records, to: view) }
        }

        /// Clears all inline values and `!important` override tracking without emitting draws
        /// (called before full `.null` reset in `prepareForRecycle`).
        func clearInline() {
            inlineCascade.clear()
        }

        /// Takes the view's motion records: a transition waits for its paint, a cancel acts now.
        func motion(_ records: [MotionRecord], view: UIView) {
            for r in records {
                switch r {
                case .transition(let t): announced[t.style] = t
                case .cancel(let style):
                    announced[style] = nil
                    TransitionRunner.cancel(style, view: view, paint: self)
                case .animations(let list):
                    // The engine says how far each one is; a base value may still change in the
                    // paint batch that follows, so they are built after it (or, with no batch,
                    // at the end of this turn of the run loop).
                    let now = CACurrentMediaTime()
                    animations = list
                    animationRuns = Dictionary(list.map { ($0.id, KeyframeRunner.run($0, now: now)) }, uniquingKeysWith: { a, _ in a })
                    animationsDirty = true
                    lostAtOnce = 0
                    if !list.isEmpty { watchWindow(view) }
                    RunLoop.main.perform(inModes: [.common]) { [weak self, weak view] in
                        guard let self, let view else { return }
                        MainActor.assumeIsolated { self.buildAnimations(view) }
                    }
                }
            }
        }

        /// The view's keyframe animations as the engine last sent them, and where each is.
        private var animations: [AnimationSpec] = []
        private var animationRuns: [UInt32: KeyframeRunner.Run] = [:]
        private var animationsDirty = false
        /// A keyframe animation of the text's color runs on the color layer.
        var keyframeInk = false

        /// Builds the keyframe animations if a record or a paint batch came since the last build,
        /// or they were lost (Motion/WindowWatch.swift).
        private func buildAnimations(_ view: UIView) {
            guard animationsDirty else { return }
            animationsDirty = false
            builtAt = CACurrentMediaTime()
            let stopped = AnimationsStopped(view)
            stopDelegate = stopped
            stoppedEarly = false
            built = KeyframeRunner.build(view, paint: self, animations, runs: animationRuns, delegate: stopped)
            if animations.isEmpty {
                windowWatch?.detach()
                windowWatch = nil
                stopDelegate = nil
            }
        }

        /// While the view has keyframe animations: tells when its layer comes into a window.
        private var windowWatch: WindowWatch?
        /// The delegate of the last build's animations.
        private var stopDelegate: AnimationsStopped?
        /// Core Animation said that an animation of the last build stopped before its end. It says
        /// so once, and also when the layer leaves its window with the animation still on it: an
        /// animation taken off after that is not reported.
        private var stoppedEarly = false
        /// The Core Animation animations of the last build.
        private var built: [KeyframeRunner.Built] = []
        private var builtAt: CFTimeInterval = 0
        /// Builds in a row whose animations were gone within 50 ms. From eight on, something takes
        /// them off as they are added: the next build is a second later, until one stays.
        private var lostAtOnce = 0

        private func watchWindow(_ view: UIView) {
            guard windowWatch == nil else { return }
            let watch = WindowWatch()
            watch.turn = { [weak self, weak view] cameIn in
                guard let self, let view else { return }
                self.windowTurn(view, cameIn: cameIn)
            }
            windowWatch = watch
            watch.attach(to: view)
        }

        /// A layout pass in a window, after the view came into it or the animations were lost.
        private func windowTurn(_ view: UIView, cameIn: Bool) {
            guard !animations.isEmpty else { return }
            if cameIn {
                lostAtOnce = 0
                // Back in a window after it left one: Core Animation reported the animations
                // stopped then, and will not report their removal. A new build is reported again.
                if stoppedEarly || KeyframeRunner.missing(built) { animationsDirty = true }
            }
            buildAnimations(view)
        }

        /// One of the view's keyframe animations stopped before its end. When it is no longer on
        /// its layer and the runner did not take it off, someone else did (UIKit, from the views
        /// of a list cell it reuses): they are built again, each where the engine's clock says.
        func animationsStopped(_ view: UIView, from delegate: AnimationsStopped) {
            // An animation of an earlier build: the runner took it off.
            guard delegate === stopDelegate else { return }
            stoppedEarly = true
            guard !animationsDirty, !animations.isEmpty, KeyframeRunner.missing(built) else { return }
            animationsDirty = true
            // Outside a window they are built when the view comes into one.
            guard let watch = windowWatch, watch.inWindow else { return }
            lostAtOnce = CACurrentMediaTime() - builtAt < 0.05 ? lostAtOnce + 1 : 0
            guard lostAtOnce >= 8 else { return watch.ask() }
            DispatchQueue.main.asyncAfter(deadline: .now() + 1) { [weak self] in
                MainActor.assumeIsolated { self?.windowWatch?.ask() }
            }
        }

        /// The layer of a running transition of a label's `color`.
        var colorOverlay: ColorOverlay?
        /// The layer of a running transition or of key frames of `text-decoration-color`.
        var decorationOverlay: ColorOverlay?
        /// The decoration lines' color changes with a transition in this batch: the color on
        /// screen before.
        private var pendingDecoration: (from: CGColor, spec: TransitionSpec)?
        /// A label's `color` changes with a transition in this batch: the color on screen before.
        private var pendingInk: (from: CGColor, spec: TransitionSpec)?

        /// The label's text styles, made if it has none yet (a color transition lays a color over
        /// the platform text).
        func textForInk() -> LabelText {
            let t = text ?? LabelText()
            text = t
            return t
        }

        /// After the batch: the transition of the text's color noted before it.
        private func runInk(_ view: UIView) {
            guard let label = view as? UILabel else { return }
            if let p = pendingInk {
                pendingInk = nil
                TextColor.transition(label, paint: self, from: p.from, p.spec)
            }
            if let p = pendingDecoration {
                pendingDecoration = nil
                TextColor.decorationTransition(label, paint: self, from: p.from, p.spec)
            }
        }

        /// `filter` changes with a transition in this batch: the layer's opacity and shadow on
        /// screen before it.
        private var pendingFilter: (opacity: Any?, shadow: ShadowLook, spec: TransitionSpec)?

        /// After the batch: the transition of `filter` noted before it.
        private func runFilter(_ view: UIView, ownsOpacity: Bool) {
            guard let p = pendingFilter else { return }
            pendingFilter = nil
            EffectMotion.transition(view, opacity: p.opacity, shadow: p.shadow, p.spec, ownsOpacity: ownsOpacity)
        }

        /// The view's box, made if it has none: key frames of what a box draws need one.
        func boxForMotion(_ view: UIView) -> BoxStyle {
            let b = box ?? BoxStyle()
            box = b
            b.capturePlatform(view)
            return b
        }

        /// The view's `opacity` as its styles say it, without `filter`'s factor.
        func ownOpacity(_ view: UIView) -> CGFloat {
            opacity ?? platformAlpha ?? view.alpha
        }

        /// A style the box or the text draws itself is about to change with a transition.
        func willTransition(_ style: UInt16, _ spec: TransitionSpec, view: UIView) {
            if style == SID.filter {
                let layer = view.layer
                pendingFilter = (TransitionRunner.onScreen(layer, "opacity"), ShadowLook(layer.presentation() ?? layer), spec)
                return
            }
            if style == SID.color, let label = view as? UILabel {
                let from = spec.from.flatMap(ColorRoles.color)?.resolvedColor(with: label.traitCollection).cgColor
                pendingInk = (from ?? TextColor.onScreen(label, paint: self), spec)
                return
            }
            if style == SID.textDecorationColor, let label = view as? UILabel {
                let from = spec.from.flatMap(ColorRoles.color)?.resolvedColor(with: label.traitCollection).cgColor
                pendingDecoration = (from ?? TextColor.decorationOnScreen(label, paint: self), spec)
                return
            }
            if BoxStyle.styles.contains(style) {
                let b = box ?? BoxStyle()
                box = b
                b.capturePlatform(view)
                b.willTransition(style, spec, view: view)
            }
        }

        /// The transition of a style the box or the text draws itself stops.
        func cancelTransition(_ style: UInt16, view: UIView) {
            if style == SID.filter { EffectMotion.cancel(view) }
            if style == SID.color, let label = view as? UILabel { TextColor.finish(label, paint: self) }
            if style == SID.textDecorationColor, let label = view as? UILabel { TextColor.finishDecoration(label, paint: self) }
            box?.cancelTransition(style, view: view)
        }

        /// Counts the batches with transitions: the latest one settles the box when it ends.
        private var motionBatch = 0

        /// Applies a batch: with the transitions announced for it, what is on screen is noted
        /// first and the animations are added once the model values are final.
        func apply(_ records: [StyleRecord], to view: UIView) -> Bool {
            let records = inlineCascade.isEmpty ? records : inlineCascade.filterCssBatch(records)
            // A paint batch may change a base value the animations' implicit frames show, or the
            // layers they run on: they are built again after it.
            if !animations.isEmpty {
                animationsDirty = true
                lostAtOnce = 0
            }
            defer { buildAnimations(view) }
            guard !announced.isEmpty else { return applyNow(records, to: view) }
            let specs = announced
            announced = [:]
            var run = TransitionRun(view: view, paint: self)
            for r in records {
                if let spec = specs[r.id] { run.willChange(r.id, spec) }
            }
            var metrics = false
            motionBatch += 1
            let batch = motionBatch
            // When every animation added below has ended (or was replaced), the box draws itself
            // as its styles say then: it kept its layers for them.
            CATransaction.begin()
            CATransaction.setCompletionBlock { [weak self, weak view] in
                guard let self, let view, self.motionBatch == batch else { return }
                self.box?.settle(view)
            }
            box?.beginMotion()
            // Inside an animation block of the app's (NitroUI's `view.animate`) UIKit would add its
            // own implicit animations to the same properties: the CSS transition is the one that
            // runs.
            UIView.performWithoutAnimation { metrics = applyNow(records, to: view) }
            box?.beginMotion()
            run.run()
            box?.runTransitions(view)
            if hidden { conceal(view) }
            runFilter(view, ownsOpacity: specs[SID.opacity] != nil)
            runInk(view)
            CATransaction.commit()
            return metrics
        }

        /// Applies the records in order, then draws the box once.
        private func applyNow(_ records: [StyleRecord], to view: UIView) -> Bool {
            var textChanged = false
            var metricsChanged = false
            var transformChanged = false
            var alphaChanged = false
            var stackChanged = false
            var visibilityChanged = false
            for r in records {
                if BoxStyle.handles(r.id) {
                    let b = box ?? BoxStyle()
                    box = b
                    _ = b.apply(r.id, r.value, to: view)
                    // A label's `text-overflow` follows its `overflow`.
                    if r.id == SID.overflow || r.id == SID.overflowY, text != nil, view is UILabel { textChanged = true }
                    continue
                }
                if r.id == SID.direction {
                    if let label = view as? UILabel {
                        let t = text ?? LabelText()
                        text = t
                        _ = t.set(r.id, r.value)
                        textChanged = true
                        metricsChanged = true
                    } else if let field = view as? UITextField {
                        applyFieldDirection(r.value, field: field)
                    } else if let tv = view as? UITextView {
                        applyTextViewDirection(r.value, textView: tv)
                    } else if let scroll = view as? UIScrollView {
                        let rtl = r.value == .keyword(CssDirection.rtl.rawValue)
                        scrollRtl = rtl
                        ScrollBox.syncDirection(scroll, rtl: rtl)
                    }
                    continue
                }
                if LabelText.handles(r.id) || TextSpec.notDrawn[r.id] != nil {
                    // A text style on anything but a label has nothing to draw (the engine sends
                    // the styles a label inherits to the label itself).
                    guard let label = view as? UILabel else { continue }
                    if let name = TextSpec.notDrawn[r.id] {
                        if r.value != .null { report("\(name) isn't drawn yet") }
                        continue
                    }
                    // The platform text is read when the styles are laid over it (`apply`).
                    let t = text ?? LabelText()
                    text = t
                    _ = t.set(r.id, r.value)
                    textChanged = true
                    if LabelText.affectsMetrics(r.id) { metricsChanged = true }
                    continue
                }
                switch r.id {
                case SID.opacity:
                    if case .number(let n) = r.value { opacity = CGFloat(min(max(n, 0), 1)) } else { opacity = nil }
                    alphaChanged = true
                case SID.filter:
                    let e = effects ?? ViewEffects()
                    effects = e
                    e.setFilter(r.value, view: view)
                    alphaChanged = true
                case SID.mixBlendMode:
                    let e = effects ?? ViewEffects()
                    effects = e
                    e.setBlend(r.value, view: view)
                case SID.colorScheme:
                    setColorScheme(r.value, view: view)
                case SID.transform, SID.translate, SID.rotate, SID.scale, SID.transformOrigin, SID.perspective, SID.perspectiveOrigin:
                    _ = transform.set(r.id, r.value)
                    transformChanged = true
                case SID.objectFit:
                    if case .keyword(let k) = r.value { objectFit = k } else { objectFit = nil }
                    objectFitTouched = true
                case SID.objectPosition:
                    if r.value != .null { report("object-position isn't drawn yet") }
                case SID.backdropFilter:
                    if r.value != .null { report("backdrop-filter isn't drawn yet") }
                case SID.transformStyle, SID.backfaceVisibility:
                    if r.value != .null { report("transform-style and backface-visibility aren't drawn yet") }
                case SID.visibility:
                    // `collapse` comes as `hidden`; `visible` as `null`.
                    hidden = r.value != .null
                    visibilityChanged = true
                    alphaChanged = true
                case SID.placeholder:
                    let p = placeholder ?? PlaceholderStyle()
                    placeholder = p
                    p.set(r.value, view: view)
                case SID.hit:
                    if case .int(let bits) = r.value { hit = bits } else { hit = 0 }
                    applyHit(view)
                case SID.stack:
                    if case .int(let rank) = r.value { stackRank = rank } else { stackRank = nil }
                    stackChanged = true
                default:
                    report("style #\(r.id) isn't a painted style")
                }
            }
            if stackChanged, stackRank != nil, let parent = view.superview { Stacking.order(parent) }
            if alphaChanged { applyAlpha(view) }
            if transformChanged { applyTransform(view) }
            box?.finish(view)
            if visibilityChanged { CssPaint.Host.onCssHiddenChanged?(view, hidden) }
            if visibilityChanged || hidden { conceal(view) }
            if textChanged, let label = view as? UILabel, let t = text {
                t.clipsInline = box?.clipsX ?? false
                t.apply(label)
                updateDecorations(label)
            }
            if !observesTraits && needsTraitObservation {
                observeTraits(view)
            }
            return metricsChanged
        }

        /// Whether any currently painted style depends on UIKit appearance, contrast, or Dynamic Type
        /// traits. Static views (`rgba`/`p3` colors, `px`/`rem` fonts) skip `registerForTraitChanges`;
        /// `rem` updates come from `WindowProbe` via `nuc_set_window`, and `UITraitLayoutDirection`
        /// only matters for trait-dependent styles (labels resolve alignment on layout in `CssLabel`
        /// / `LabelView`, and explicit `direction` / `text-align` arrives through paint batches).
        private var needsTraitObservation: Bool {
            placeholder != nil || effects?.needsTraits == true || box?.needsTraits == true || text?.needsTraits == true
        }

        /// The decoration lines the painter draws itself (`Decorations.swift`), when the text's styles ask for them.
        private(set) var decorations: DecorationLines?

        func updateDecorations(_ label: UILabel) {
            guard let t = text, t.spec.drawsOwnLines, let ink = t.decorationInk(label) else {
                decorations?.remove()
                decorations = nil
                return
            }
            let d = decorations ?? DecorationLines()
            decorations = d
            d.update(label, spec: t.spec, color: ink)
        }

        func resized(_ view: UIView) {
            // A sampled matrix and the box's layers follow the size.
            if !animations.isEmpty {
                animationsDirty = true
                buildAnimations(view)
            }
            if colorOverlay != nil, let label = view as? UILabel { TextColor.refresh(label, paint: self) }
            if decorationOverlay != nil, let label = view as? UILabel { TextColor.refreshDecoration(label, paint: self) }
            if decorations != nil, let label = view as? UILabel { updateDecorations(label) }
            box?.boundsChanged(view)
            if scrollRtl, let scroll = view as? UIScrollView { ScrollBox.resized(scroll) }
            if hidden { conceal(view) }
            // The matrix is about the view's center or its origin: both move with its size.
            if platformTransform != nil { applyTransform(view) }
        }

        func traitsChanged(_ view: UIView) {
            box?.resolveColors(view)
            placeholder?.apply(view)
            effects?.applyLayerShadow(view)
            if let label = view as? UILabel, let text, !text.isEmpty {
                text.apply(label)
                updateDecorations(label)
            }
        }

        /// Re-asserts `CssPaint`'s authoritative host-layer properties (`backgroundColor`,
        /// `clipsToBounds`, `alpha`, `transform`) after a host framework update (such as React
        /// Native's `[super updateProps:]` or `[super updateLayoutMetrics:]`) without marking
        /// animations dirty, starting transitions, or recreating sublayers.
        func reconcileHostLayer(_ view: UIView) {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            defer { CATransaction.commit() }
            UIView.performWithoutAnimation {
                if let box {
                    box.reconcileHostLayer(view)
                } else {
                    if view.backgroundColor != nil { view.backgroundColor = nil }
                    if view.clipsToBounds { view.clipsToBounds = false }
                }

                let shown: CGFloat = hidden && Concealment.isLeaf(view) ? 0 : 1
                let f = (effects?.filterOpacity ?? 1) * shown
                let targetAlpha: CGFloat = (opacity == nil && f == 1)
                    ? (platformAlpha ?? 1)
                    : ((opacity ?? platformAlpha ?? 1) * f)
                if abs(view.alpha - targetAlpha) > 1e-6 {
                    view.alpha = targetAlpha
                }

                let layer = view.layer
                let targetTransform: CATransform3D = transform.isEmpty
                    ? (platformTransform?.own ?? CATransform3DIdentity)
                    : drawnMatrix(transform, view: view)
                if !CATransform3DEqualToTransform(layer.transform, targetTransform) {
                    layer.transform = targetTransform
                }

                if let effects {
                    effects.reconcileHostLayer(view)
                } else {
                    if layer.shadowOpacity != 0 { layer.shadowOpacity = 0 }
                    if layer.shadowColor != nil { layer.shadowColor = nil }
                    if layer.compositingFilter != nil { layer.compositingFilter = nil }
                }
            }
        }

        // MARK: Parts

        /// `opacity` times `filter`'s `opacity()`; neither set: the view's own alpha.
        /// `-nuc-hit` on the view: nucss's own view classes take the mode (`CssHitTarget`); another view
        /// (NitroUI's label, image, text field, scroll view) can only be switched off whole, with its own
        /// `isUserInteractionEnabled`, which is put back after. A view of another class whose children are targets
        /// while it is none (bit 1 alone) stays a target: a limit, docs/STACKING.md.
        private func applyHit(_ view: UIView) {
            if let target = view as? CssHitTarget {
                target.cssHitMode = UInt8(truncatingIfNeeded: hit)
                return
            }
            let blocked = hit & Int32(CssHit.notSubtree) != 0
            if let onHitBlock = CssPaint.Host.onHitBlockChanged {
                onHitBlock(view, blocked)
            } else if blocked {
                if platformUserInteractionEnabled == nil {
                    platformUserInteractionEnabled = view.isUserInteractionEnabled
                }
                view.isUserInteractionEnabled = false
            } else if let saved = platformUserInteractionEnabled {
                platformUserInteractionEnabled = nil
                view.isUserInteractionEnabled = saved
            }
        }

        /// A hidden container draws nothing of its own, its children what they say; it shows its own again when
        /// visible (Visibility.swift). A hidden leaf is transparent (`applyAlpha`).
        private func conceal(_ view: UIView) {
            guard !Concealment.isLeaf(view) else { return }
            if hidden {
                let c = concealment ?? Concealment()
                concealment = c
                c.conceal(view)
            } else if let c = concealment {
                concealment = nil
                c.reveal(view)
                box?.redraw(view)
            }
        }

        private func applyAlpha(_ view: UIView) {
            // A hidden leaf: nothing of it shows, and UIKit gives no touch to a view this transparent.
            let shown: CGFloat = hidden && Concealment.isLeaf(view) ? 0 : 1
            let f = (effects?.filterOpacity ?? 1) * shown
            if opacity == nil && f == 1 {
                if let a = platformAlpha {
                    view.alpha = a
                    platformAlpha = nil
                }
                return
            }
            if platformAlpha == nil { platformAlpha = view.alpha }
            view.alpha = (opacity ?? platformAlpha ?? 1) * f
        }

        /// The transform styles on the view's layer: its own matrix, drawn flat in its parent's
        /// plane, as the layer's transform; its children's perspective as its `sublayerTransform`.
        /// None set: the view's own.
        private func applyTransform(_ view: UIView) {
            let layer = view.layer
            if transform.isEmpty {
                if let p = platformTransform {
                    layer.transform = p.own
                    setSublayerTransform(p.sublayer, view)
                    platformTransform = nil
                }
                followMoves(view, false)
                return
            }
            if platformTransform == nil { platformTransform = (layer.transform, layer.sublayerTransform) }
            let size = view.bounds.size
            let m = drawnMatrix(transform, view: view)
            if !CATransform3DEqualToTransform(layer.transform, m) { layer.transform = m }
            setSublayerTransform(transform.sublayer(size: size), view)
            followMoves(view, !transform.isAffine(size: size))
        }

        /// The matrix the view's layer is drawn with for the transform styles `t`: flat in the
        /// parent's plane, with the parent's perspective (`ViewTransform.drawn`); the parent's
        /// transform styles `parent` instead of its own (a transition's explicit start).
        func drawnMatrix(_ t: ViewTransform, view: UIView, parent: ViewTransform? = nil) -> CATransform3D {
            let p = parent.flatMap { styles in view.superview.flatMap { Self.perspective(styles, of: $0, for: view) } }
            return t.drawn(size: view.bounds.size, parent: parent == nil ? Self.parentPerspective(of: view) : p)
        }

        /// The children whose CSS turns them in 3D: their matrices hold this view's perspective.
        func turnedChildren(_ view: UIView) -> [UIView] {
            view.subviews.filter { child in
                guard let paint = ViewPaint.existing(child), paint.platformTransform != nil else { return false }
                return !paint.transform.isAffine(size: child.bounds.size)
            }
        }

        /// The perspective the view's parent gives it (the parent's CSS `perspective` around its
        /// `perspective-origin`), as a matrix of the view's layer, about its center; `nil` when the
        /// parent has none. CSS draws a child turned in 3D through its parent's perspective and
        /// then flattens it into the parent's plane. The parent's `sublayerTransform` would apply
        /// the perspective after the child's own matrix, too late to flatten, so each child takes
        /// it into its own matrix, as seen from where it is. (On a flat child the parent's
        /// `sublayerTransform` changes nothing; it stays for a child NitroUI itself turns in 3D.)
        static func parentPerspective(of view: UIView) -> CATransform3D? {
            guard let parent = view.superview, let styles = existing(parent)?.transform else { return nil }
            return perspective(styles, of: parent, for: view)
        }

        /// The perspective of `parent`'s transform styles `styles` for its child `view`, as
        /// `parentPerspective` gives it.
        private static func perspective(_ styles: ViewTransform, of parent: UIView, for view: UIView) -> CATransform3D? {
            guard let distance = styles.perspective else { return nil }
            let o = styles.perspectiveOrigin
            let b = parent.bounds
            // The origin in the parent's coordinates, which the view's position is in.
            let x = b.minX + (o.count >= 2 ? CGFloat(o[0]) : b.width / 2)
            let y = b.minY + (o.count >= 2 ? CGFloat(o[1]) : b.height / 2)
            // The view's layer is anchored at its center (`Transforms.swift`).
            let at = view.layer.position, size = view.bounds.size
            return Transforms3D.perspective(distance, origin: CGPoint(x: x - at.x + size.width / 2, y: y - at.y + size.height / 2), size: size)
        }

        /// The children's perspective; the children turned in 3D take it into their own matrices.
        private func setSublayerTransform(_ s: CATransform3D, _ view: UIView) {
            guard !CATransform3DEqualToTransform(view.layer.sublayerTransform, s) else { return }
            view.layer.sublayerTransform = s
            for child in view.subviews { ViewPaint.existing(child)?.parentPerspectiveChanged(child) }
        }

        /// The perspective the view's parent gives it changed, or where the view is under it:
        /// its matrix, and its keyframe animations sampled with it, again.
        private func parentPerspectiveChanged(_ view: UIView) {
            guard platformTransform != nil, !transform.isAffine(size: view.bounds.size) else { return }
            applyTransform(view)
            if !animations.isEmpty {
                animationsDirty = true
                buildAnimations(view)
            }
        }

        /// Follows the layer's moves (NitroUI places a view by its center) while the view is turned
        /// in 3D: a move changes the perspective its parent gives it.
        private func followMoves(_ view: UIView, _ on: Bool) {
            guard on else {
                moves?.invalidate()
                moves = nil
                return
            }
            guard moves == nil else { return }
            moves = view.layer.observe(\.position) { [weak self, weak view] _, _ in
                MainActor.assumeIsolated {
                    guard let self, let view, ViewPaint.parentPerspective(of: view) != nil else { return }
                    self.parentPerspectiveChanged(view)
                }
            }
        }

        /// `color-scheme` as the view's `overrideUserInterfaceStyle`; `null` the view's own.
        private func setColorScheme(_ value: StyleValue, view: UIView) {
            guard let style = ColorSchemes.style(value) else {
                if case .keyword(let k) = value { report("color-scheme #\(k) is unknown") }
                if let p = platformScheme {
                    view.overrideUserInterfaceStyle = p
                    platformScheme = nil
                }
                return
            }
            if platformScheme == nil { platformScheme = view.overrideUserInterfaceStyle }
            view.overrideUserInterfaceStyle = style
        }

        private func applyFieldDirection(_ value: StyleValue, field: UITextField) {
            guard case .keyword(let k) = value, let dir = CssDirection(rawValue: k) else {
                if let p = platformFieldDirection {
                    field.semanticContentAttribute = p.semantic
                    if p.touchedAlignment { field.textAlignment = p.alignment }
                    platformFieldDirection = nil
                }
                return
            }
            if platformFieldDirection == nil {
                platformFieldDirection = (field.semanticContentAttribute, field.textAlignment, field.textAlignment == .natural)
            }
            let rtl = dir == .rtl
            field.semanticContentAttribute = rtl ? .forceRightToLeft : .forceLeftToRight
            if platformFieldDirection?.touchedAlignment == true {
                field.textAlignment = rtl ? .right : .left
            }
        }

        private func applyTextViewDirection(_ value: StyleValue, textView: UITextView) {
            guard case .keyword(let k) = value, let dir = CssDirection(rawValue: k) else {
                if let p = platformFieldDirection {
                    textView.semanticContentAttribute = p.semantic
                    if p.touchedAlignment { textView.textAlignment = p.alignment }
                    platformFieldDirection = nil
                }
                return
            }
            if platformFieldDirection == nil {
                platformFieldDirection = (textView.semanticContentAttribute, textView.textAlignment, textView.textAlignment == .natural)
            }
            let rtl = dir == .rtl
            textView.semanticContentAttribute = rtl ? .forceRightToLeft : .forceLeftToRight
            if platformFieldDirection?.touchedAlignment == true {
                textView.textAlignment = rtl ? .right : .left
            }
        }

        /// A painted view follows its traits by itself on iOS 17 and later.
        private func observeTraits(_ view: UIView) {
            guard !observesTraits else { return }
            observesTraits = true
            if #available(iOS 17.0, *) {
                let traits: [UITrait] = [UITraitUserInterfaceStyle.self, UITraitAccessibilityContrast.self,
                                         UITraitPreferredContentSizeCategory.self, UITraitLayoutDirection.self]
                view.registerForTraitChanges(traits) { (v: UIView, _: UITraitCollection) in
                    ViewPaint.existing(v)?.traitsChanged(v)
                }
            }
        }
    }
}
