// Clip, mask, `filter` and `mix-blend-mode` on UIKit.
//
// - `clip-path` is a shape layer that masks the view and its children.
// - `mask-image` is a container of the mask's layers (`LayersPainter`), the view's mask too.
// - A view's layer has one `mask`: the box's own shape (a painted box masked to its corners), the
//   clip path and the mask image are chained — each the mask of the one before it — so the view
//   is masked by all of them (`ViewMasks`). With none of them the view's own mask is back.
// - `filter`: `drop-shadow()` is the layer's own shadow without a path, which follows the alpha of
//   everything the view draws, and `opacity()` multiplies the view's opacity.
// - `mix-blend-mode` is the layer's `compositingFilter`.
//
// Not drawn:
// - the other `filter` functions (`blur`, `brightness`, …): they need the view hosted in a wrapper
//   (SwiftUI) while it has one, a wrapper view NitroUI's tree has no place for;
// - `backdrop-filter`: a `UIVisualEffectView` inserted as the view's first subview, which NitroUI's
//   child indices would count;
// - the isolation of a parent whose children blend (masking the parent would stop the blend at
//   it): here a blending view blends with everything under it in the window;
// - touches limited to the clip path (that needs `point(inside:)` overridden; NitroUI's views can't
//   be changed from here);
// Transitions and key frames of the clip path and of `filter` are in Paint/BoxStyle.swift and
// Motion/EffectMotion.swift.

internal import UIKit

extension CssPaint {
    /// What masks a view's layer, chained: the box's own shape, the clip path, the mask image.
    @MainActor
    final class ViewMasks {
        /// The box's shape of a painter that masks the view to its corners (`BoxPainter.clipMask`).
        var box: CALayer?
        var clip: CAShapeLayer?
        var image: CALayer?
        /// What the box's shape lets through besides the box: the outline's ring.
        var boxUnion: CGPath?
        /// The view's own mask before the box first changed it, shown when none of these is set.
        var platformMask: CALayer?
        /// Made with the first outline ring it lets through.
        private var union: CAShapeLayer?

        /// Puts the chain on the view's layer.
        func apply(_ view: UIView) {
            if box == nil && clip == nil && image == nil {
                if let union, union.superlayer != nil { union.removeFromSuperlayer() }
                if view.layer.mask !== platformMask { view.layer.mask = platformMask }
                if view is UIScrollView { ScrollBox.repin(view) }
                return
            }
            let chain = [box, clip, image].compactMap { $0 }
            // In the box's own coordinates, as every layer of the painter (a scroll view's bounds don't start at 0).
            let bounds = CGRect(origin: .zero, size: view.layer.bounds.size)
            if let box, let ring = boxUnion {
                let union = self.union ?? CAShapeLayer()
                self.union = union
                union.path = ring
                union.fillColor = UIColor.black.cgColor
                if union.superlayer !== box { box.addSublayer(union) }
            } else if let union, union.superlayer != nil {
                union.removeFromSuperlayer()
            }
            for (k, l) in chain.enumerated() {
                if l.frame != bounds { l.frame = bounds }
                let next = k + 1 < chain.count ? chain[k + 1] : nil
                if l.mask !== next { l.mask = next }
            }
            let top = chain.first ?? platformMask
            if view.layer.mask !== top { view.layer.mask = top }
            if view is UIScrollView { ScrollBox.repin(view) }
        }
    }

    /// `clip-path`: its path, the layer that masks by it.
    @MainActor
    final class ClipPath {
        let layer = CAShapeLayer()
        private(set) var value = PathValue(evenOdd: false, commands: [])
        private(set) var path = CGMutablePath()

        init() {
            layer.name = "css.clip-path"
        }

        var isEmpty: Bool { value.commands.isEmpty }

        /// `none` drawn as a path, for key frames that animate between it and a shape: a
        /// rectangle far larger than any view.
        private(set) var isEverything = false

        static let everything: CGPath = CGPath(rect: CGRect(x: -1e5, y: -1e5, width: 2e5, height: 2e5), transform: nil)

        func setEverything() {
            value = PathValue(evenOdd: false, commands: [])
            path = CGMutablePath()
            path.addPath(Self.everything)
            layer.path = path
            layer.fillRule = .nonZero
            isEverything = true
        }

        /// Sets the path; `true` if it changed.
        @discardableResult
        func set(_ v: PathValue) -> Bool {
            guard v != value || isEverything else { return false }
            isEverything = false
            value = v
            path = Self.path(v)
            layer.path = path
            layer.fillRule = v.evenOdd ? .evenOdd : .nonZero
            return true
        }

        /// Whether a point of the view's bounds is inside the clip.
        func contains(_ p: CGPoint) -> Bool {
            isEmpty || path.contains(p, using: value.evenOdd ? .evenOdd : .winding)
        }

        static func path(_ v: PathValue) -> CGMutablePath {
            let p = CGMutablePath()
            func pt(_ x: Float, _ y: Float) -> CGPoint { CGPoint(x: CGFloat(x), y: CGFloat(y)) }
            for c in v.commands {
                switch c {
                case .move(let x, let y): p.move(to: pt(x, y))
                case .line(let x, let y):
                    if p.isEmpty { p.move(to: pt(x, y)) } else { p.addLine(to: pt(x, y)) }
                case .cubic(let x1, let y1, let x2, let y2, let x, let y):
                    if p.isEmpty { p.move(to: pt(x1, y1)) }
                    p.addCurve(to: pt(x, y), control1: pt(x1, y1), control2: pt(x2, y2))
                case .close:
                    if !p.isEmpty { p.closeSubpath() }
                }
            }
            return p
        }
    }

    /// The view's own layer shadow before `drop-shadow()` first changed it.
    struct PlatformShadow {
        var color: CGColor?
        var offset: CGSize
        var radius: CGFloat
        var opacity: Float
        var path: CGPath?

        @MainActor init(_ layer: CALayer) {
            color = layer.shadowColor
            offset = layer.shadowOffset
            radius = layer.shadowRadius
            opacity = layer.shadowOpacity
            path = layer.shadowPath
        }

        @MainActor func restore(_ layer: CALayer) {
            layer.shadowColor = color
            layer.shadowOffset = offset
            layer.shadowRadius = radius
            layer.shadowOpacity = opacity
            layer.shadowPath = path
        }
    }

    /// `filter` and `mix-blend-mode` of a view.
    @MainActor
    final class ViewEffects {
        /// The product of `filter`'s `opacity()` functions.
        private(set) var filterOpacity: CGFloat = 1
        /// `drop-shadow()` on the layer.
        private(set) var layerShadow: (x: Float, y: Float, blur: Float, color: StyleValue)?

        /// Whether any active effect color depends on UIKit traits.
        var needsTraits: Bool { layerShadow?.color.isTraitDependent == true }

        /// What a `filter` value draws here: the product of its `opacity()` functions and its last
        /// `drop-shadow()`.
        static func parts(_ value: StyleValue) -> (opacity: Float, shadow: (x: Float, y: Float, blur: Float, color: StyleValue)?) {
            let filters: [Filter] = if case .filters(let f) = value { f } else { [] }
            var opacity: Float = 1
            var shadow: (x: Float, y: Float, blur: Float, color: StyleValue)?
            for f in filters {
                switch f {
                case .amount(.opacity, let o): opacity *= min(max(o, 0), 1)
                case .dropShadow(let x, let y, let blur, let color): shadow = (x, y, blur, color)
                default: break
                }
            }
            return (opacity, shadow)
        }
        private var platformShadow: PlatformShadow?
        private(set) var blend: UInt16 = 0
        /// The layer's own `compositingFilter` before the first blend mode.
        private var platformBlend: Any??

        /// `filter`: `opacity()` and one `drop-shadow()`; anything else is reported and not drawn.
        func setFilter(_ value: StyleValue, view: UIView) {
            let filters: [Filter] = if case .filters(let f) = value { f } else { [] }
            var opacity: Float = 1
            var shadow: (x: Float, y: Float, blur: Float, color: StyleValue)?
            for f in filters {
                switch f {
                case .amount(.opacity, let o): opacity *= min(max(o, 0), 1)
                case .dropShadow(let x, let y, let blur, let color):
                    if shadow != nil { CssPaint.report("filter: only the last drop-shadow() is drawn") }
                    shadow = (x, y, blur, color)
                case .amount(let op, _): CssPaint.report("filter: \(op)() isn't drawn yet")
                case .material: CssPaint.report("filter: -nuc-material() is a backdrop's, ignored")
                }
            }
            filterOpacity = CGFloat(opacity)
            layerShadow = shadow
            applyLayerShadow(view)
        }

        /// `drop-shadow()` as the layer's shadow: no path, so it follows what the view draws.
        func applyLayerShadow(_ view: UIView) {
            let l = view.layer
            guard let s = layerShadow else {
                if let p = platformShadow {
                    p.restore(l)
                    platformShadow = nil
                }
                return
            }
            if platformShadow == nil { platformShadow = PlatformShadow(l) }
            l.shadowPath = nil
            l.shadowOffset = CGSize(width: CGFloat(s.x), height: CGFloat(s.y))
            // CSS's blur radius is twice the deviation; Core Animation's radius is the deviation.
            l.shadowRadius = CGFloat(max(s.blur, 0)) / 2
            l.shadowOpacity = 1
            l.shadowColor = (ColorRoles.color(s.color) ?? .black).resolvedColor(with: view.traitCollection).cgColor
        }

        /// `mix-blend-mode` as the layer's `compositingFilter`.
        func setBlend(_ value: StyleValue, view: UIView) {
            let code: UInt16 = if case .keyword(let k) = value { k } else { 0 }
            if code != 0, BlendNames.name(code) == nil { CssPaint.report("mix-blend-mode #\(code), normal") }
            blend = BlendNames.name(code) == nil ? 0 : code
            if platformBlend == nil { platformBlend = .some(view.layer.compositingFilter) }
            if blend == 0 {
                view.layer.compositingFilter = platformBlend ?? nil
                platformBlend = nil
            } else {
                view.layer.compositingFilter = BlendNames.name(blend)
            }
        }

        /// Re-asserts authoritative host-layer `shadow*` (for `filter: drop-shadow()`) and
        /// `compositingFilter` (for `mix-blend-mode`) after a framework update (`[super updateProps:]`).
        func reconcileHostLayer(_ view: UIView) {
            let l = view.layer
            if layerShadow != nil {
                applyLayerShadow(view)
            } else {
                if l.shadowOpacity != 0 { l.shadowOpacity = 0 }
                if l.shadowColor != nil { l.shadowColor = nil }
            }
            if blend != 0 {
                l.compositingFilter = BlendNames.name(blend)
            } else if l.compositingFilter != nil {
                l.compositingFilter = nil
            }
        }
    }
}
