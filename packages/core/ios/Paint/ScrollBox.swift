// A scroll view painted by CSS. The scroll view is NitroUI's (`UIScrollView`) and scrolling is its own; this file is
// what the painter does because its box is one.
//
// - The border. NitroUI's content view sits at the border's offset (the engine's frame for it starts at the padding
//   box) and sets the scroll view's `contentSize` to where it ends: its offset plus its size. The scrollable area
//   would then end at the content's end, under the far border: the scroll view gets the far border's width as its
//   content inset at the far edges (bottom, right), and its indicators are kept inside the border. Properties set
//   when a border width changes; nothing per scroll frame.
// - The painter's own layers. What this painter draws with layers of its own (a gradient or image background, a border
//   that is not one solid line all around, corners with different radii, shadows, an outline) is a sublayer of the
//   view's layer, and a clip path or a mask is the layer's mask; all are laid out in the box's own coordinates, from
//   (0, 0). A `UIScrollView` scrolls by moving its bounds' origin, which moves its sublayers and its mask with its
//   content — also at rest, when the safe area under a bar is added to it and its bounds start above zero. `ScrollPin`
//   keeps them at the visible box: each layer at its own place plus the bounds' origin, again whenever the origin
//   changes (key-value observing of `contentOffset`: synchronous, so the same frame; not the scroll view's delegate,
//   which is NitroUI's) and whenever the painter laid a layer out. Only a scroll view that has such layers is observed.

internal import UIKit

extension CssPaint {
    @MainActor
    enum ScrollBox {
        /// The used border widths (top, right, bottom, left) of a view that may be a scroll view, and whether the
        /// painter has layers of its own on it.
        static func sync(_ view: UIView, borders w: [CGFloat], paintsLayers: Bool) {
            guard let scroll = view as? UIScrollView else { return }
            let inset = UIEdgeInsets(top: 0, left: 0, bottom: w[2], right: w[1])
            if scroll.contentInset != inset { scroll.contentInset = inset }
            let bars = UIEdgeInsets(top: w[0], left: w[3], bottom: w[2], right: w[1])
            if scroll.verticalScrollIndicatorInsets != bars { scroll.verticalScrollIndicatorInsets = bars }
            if scroll.horizontalScrollIndicatorInsets != bars { scroll.horizontalScrollIndicatorInsets = bars }
            if paintsLayers || scroll.layer.mask != nil {
                ScrollPin.of(scroll, make: true)?.pin()
            } else if let pin = ScrollPin.of(scroll, make: false) {
                pin.pin()
                pin.release()
            }
        }

        /// After the painter laid out layers of a view outside a whole box pass (its masks, its background layers).
        static func repin(_ view: UIView) {
            guard let scroll = view as? UIScrollView else { return }
            let pin = ScrollPin.of(scroll, make: scroll.layer.mask != nil || ScrollPin.layers(of: scroll).isEmpty == false)
            pin?.pin()
        }

        /// Sets whether a scroll view's CSS `direction` is RTL: starts scrolled to its right edge once content
        /// overflows, and resets to the left edge if toggled back to LTR.
        static func syncDirection(_ scroll: UIScrollView, rtl: Bool) {
            if rtl {
                ScrollRtl.of(scroll, make: true)?.tryInitialize()
            } else if let state = ScrollRtl.of(scroll, make: false) {
                let wasInitialized = state.initialized
                state.release()
                let minX = -scroll.adjustedContentInset.left
                if wasInitialized && scroll.contentOffset.x > minX + 0.5 {
                    scroll.contentOffset = CGPoint(x: minX, y: scroll.contentOffset.y)
                }
            }
        }

        /// Re-checks RTL initial offset after the scroll view's bounds change.
        static func resized(_ scroll: UIScrollView) {
            ScrollRtl.of(scroll, make: false)?.tryInitialize()
        }
    }

    /// Initializes an RTL `UIScrollView`'s horizontal `contentOffset` to its right edge once both its bounds and its
    /// content view's `contentSize` are populated, and keeps it anchored to the right edge as content grows while the
    /// user has not scrolled away from the start edge (zero overhead on LTR scroll views).
    @MainActor
    final class ScrollRtl {
        private weak var scroll: UIScrollView?
        private var observation: NSKeyValueObservation?
        private var lastMaxX: CGFloat?
        private(set) var initialized = false
        nonisolated(unsafe) private static var key: UInt8 = 0

        static func of(_ scroll: UIScrollView, make: Bool) -> ScrollRtl? {
            if let existing = objc_getAssociatedObject(scroll, &key) as? ScrollRtl { return existing }
            guard make else { return nil }
            let created = ScrollRtl(scroll)
            objc_setAssociatedObject(scroll, &key, created, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
            return created
        }

        private init(_ scroll: UIScrollView) {
            self.scroll = scroll
            observation = scroll.observe(\.contentSize) { [weak self] _, _ in
                MainActor.assumeIsolated { self?.tryInitialize() }
            }
        }

        func tryInitialize() {
            guard let scroll, scroll.bounds.width > 0 else { return }
            let inset = scroll.adjustedContentInset
            let minX = -inset.left
            let maxX = max(minX, scroll.contentSize.width + inset.right - scroll.bounds.width)
            guard maxX > minX + 0.5 else {
                if initialized { lastMaxX = minX }
                return
            }
            if !initialized {
                initialized = true
                lastMaxX = maxX
                if abs(scroll.contentOffset.x - maxX) > 0.5 {
                    scroll.contentOffset = CGPoint(x: maxX, y: scroll.contentOffset.y)
                }
            } else if let prev = lastMaxX {
                let atStartEdge = abs(scroll.contentOffset.x - prev) <= 1.0
                lastMaxX = maxX
                if atStartEdge && abs(maxX - prev) > 0.5 {
                    scroll.contentOffset = CGPoint(x: maxX, y: scroll.contentOffset.y)
                }
            }
        }

        func release() {
            observation = nil
            if let scroll { objc_setAssociatedObject(scroll, &Self.key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC) }
        }
    }

    /// Keeps the painter's layers of one scroll view at its visible box (see the head of this file).
    @MainActor
    final class ScrollPin {
        private weak var scroll: UIScrollView?
        private var observation: NSKeyValueObservation?
        nonisolated(unsafe) private static var key: UInt8 = 0
        /// Where a layer is in the box's own coordinates, and where the pin put it last (to tell a layer the
        /// painter laid out since: it is at its own place again).
        private static let own = "cssScrollOwn"
        private static let put = "cssScrollPut"

        static func of(_ scroll: UIScrollView, make: Bool) -> ScrollPin? {
            if let pin = objc_getAssociatedObject(scroll, &key) as? ScrollPin { return pin }
            guard make else { return nil }
            let pin = ScrollPin(scroll)
            objc_setAssociatedObject(scroll, &key, pin, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
            return pin
        }

        private init(_ scroll: UIScrollView) {
            self.scroll = scroll
            // UIKit changes `contentOffset` on the main thread, and the change is observed before the call returns.
            observation = scroll.observe(\.contentOffset) { [weak self] _, _ in
                MainActor.assumeIsolated { self?.pin() }
            }
        }

        /// The painter's layers on the scroll view's layer: its named sublayers (`css.…`), and the layer's mask.
        static func layers(of scroll: UIScrollView) -> [CALayer] {
            var all = (scroll.layer.sublayers ?? []).filter { $0.name?.hasPrefix("css.") == true }
            if let mask = scroll.layer.mask { all.append(mask) }
            return all
        }

        func pin() {
            guard let scroll else { return }
            let origin = scroll.bounds.origin
            let layers = Self.layers(of: scroll)
            guard !layers.isEmpty else { return }
            CATransaction.begin()
            // Inside an animation of the offset the layers go with it; otherwise at once.
            CATransaction.setDisableActions(UIView.inheritedAnimationDuration <= 0)
            for l in layers {
                let put = (l.value(forKey: Self.put) as? NSValue)?.cgPointValue
                let own = put == l.position ? ((l.value(forKey: Self.own) as? NSValue)?.cgPointValue ?? l.position) : l.position
                let at = CGPoint(x: own.x + origin.x, y: own.y + origin.y)
                if l.position != at { l.position = at }
                l.setValue(NSValue(cgPoint: own), forKey: Self.own)
                l.setValue(NSValue(cgPoint: at), forKey: Self.put)
            }
            CATransaction.commit()
        }

        /// Nothing of the painter's is left on the scroll view: it is observed no more.
        func release() {
            observation = nil
            if let scroll { objc_setAssociatedObject(scroll, &Self.key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC) }
        }
    }
}
