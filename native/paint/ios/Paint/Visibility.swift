// `visibility: hidden` (and `collapse`, which the engine sends as `hidden`): the view keeps its place in the layout
// and draws nothing of its own, while a child whose own `visibility` is `visible` still shows (CSS Display 3 §4;
// the property inherits, so a child hides too unless it says otherwise).
//
// UIKit's `isHidden` and a zero alpha hide the whole subtree, and NitroUI writes `isHidden` itself (React's Suspense),
// so neither fits a container. A container's own drawing is taken away instead: its layer's background, border and
// shadow, and every sublayer that is no subview's (the box's layers: backgrounds, borders, shadows, the outline).
// A leaf — a label, an image, a text field, which have no children of NitroUI's — is made transparent by the paint's
// alpha (`ViewPaint.applyAlpha`), which also keeps UIKit from giving it touches.

internal import UIKit

extension CssPaint {
    @MainActor
    final class Concealment {
        /// What the view's own layer had when it was hidden: put back for a view whose box nucss doesn't draw
        /// (a box it draws is drawn again from its styles).
        private var background: CGColor?
        private var borderWidth: CGFloat = 0
        private var shadowOpacity: Float = 0
        private var taken = false
        /// The sublayers hidden here, shown again when the view is visible.
        private var layers: [CALayer] = []

        /// A view with no children of NitroUI's: its own drawing is all of it.
        static func isLeaf(_ view: UIView) -> Bool {
            view is UILabel || view is UIImageView || view is UITextField || view is UITextView
        }

        func conceal(_ view: UIView) {
            let l = view.layer
            if !taken {
                taken = true
                background = l.backgroundColor
                borderWidth = l.borderWidth
                shadowOpacity = l.shadowOpacity
            }
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            defer { CATransaction.commit() }
            // The layer's, not the view's: NitroUI's container drops its gradient on a new `backgroundColor`.
            l.backgroundColor = nil
            l.borderWidth = 0
            l.shadowOpacity = 0
            let children = Set(view.subviews.map { ObjectIdentifier($0.layer) })
            for s in l.sublayers ?? [] where !children.contains(ObjectIdentifier(s)) && !s.isHidden && !(s is WindowWatch) {
                s.isHidden = true
                layers.append(s)
            }
        }

        func reveal(_ view: UIView) {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            defer { CATransaction.commit() }
            for s in layers { s.isHidden = false }
            layers = []
            guard taken else { return }
            let l = view.layer
            l.backgroundColor = background
            l.borderWidth = borderWidth
            l.shadowOpacity = shadowOpacity
            taken = false
        }
    }
}
