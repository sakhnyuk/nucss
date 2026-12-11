// Keyframe animations that someone else takes off a view's layers are put back
// (docs/internals/MOTION.md, "Animations taken off the layers").
//
// UIKit removes every animation of a list cell's views when the cell is reused, and NitroUI's
// `List` keeps a row's views in the cell. The engine still counts the animation as running, and
// sends nothing. So a view with keyframe animations has two things, and a view without them has
// neither:
//
// - `AnimationsStopped`, the delegate of the view's keyframe animations. Core Animation tells it
//   when one stops before its end; if one is then missing from its layer, they are built again.
//   Core Animation says so once per animation, and also when the layer leaves its window with the
//   animation still on it: an animation taken off after that is not reported.
// - `WindowWatch`, a layer of nucss's on the view's layer with nothing to draw. Core Animation
//   tells a layer when it comes into a window's layer tree and when it leaves it (the layer events
//   `kCAOnOrderIn` and `kCAOnOrderOut`). A view that comes back into a window builds its
//   animations again when one was reported stopped while it was away, so the new ones are
//   reported again.
//
// Both build with `ViewPaint.buildAnimations`, as a record and a paint batch do: each animation
// where the engine's clock says it is (`KeyframeRunner.Run`), not from its start.

internal import UIKit

extension CssPaint {
    /// A layer on a view's layer that knows whether it is in a window's layer tree, and calls back
    /// in a layout pass while it is: after it came into one, and after `ask()`.
    ///
    /// The callback is in a layout pass, not in the layer event: the event arrives while Core
    /// Animation walks the layers that came in (this one before the view's own), and a layout pass
    /// asked for then runs after the walk and before the frame is drawn.
    final class WindowWatch: CALayer, CAAction {
        static let layerName = "nucss.window"

        /// Whether the layer is in the layer tree of a window.
        private(set) var inWindow = false
        /// Called in a layout pass in a window. `cameIn`: the layer came into the window since the
        /// last call.
        var turn: (@MainActor (_ cameIn: Bool) -> Void)?
        private var cameIn = false
        private var asked = false
        private var attaching = false

        override init() {
            super.init()
            name = Self.layerName
        }

        /// Core Animation copies a layer for what is on screen (its presentation layer).
        override init(layer: Any) {
            super.init(layer: layer)
        }

        required init?(coder: NSCoder) {
            fatalError("init(coder:) has not been implemented")
        }

        /// Puts the watch on the view's layer. In a window it is told so at once.
        func attach(to view: UIView) {
            attaching = true
            view.layer.addSublayer(self)
            attaching = false
        }

        func detach() {
            turn = nil
            removeFromSuperlayer()
        }

        /// Asks for a call of `turn` in the next layout pass in a window.
        func ask() {
            asked = true
            setNeedsLayout()
        }

        /// The layer's own events only: it draws nothing, so nothing of it animates.
        override func action(forKey event: String) -> (any CAAction)? {
            event == kCAOnOrderIn || event == kCAOnOrderOut ? self : nil
        }

        func run(forKey event: String, object anObject: Any, arguments dict: [AnyHashable: Any]?) {
            if event == kCAOnOrderIn {
                inWindow = true
                // Put on a layer already in a window: whoever attached it builds as it did before.
                guard !attaching else { return }
                cameIn = true
                setNeedsLayout()
            } else if event == kCAOnOrderOut {
                inWindow = false
            }
        }

        override func layoutSublayers() {
            super.layoutSublayers()
            // UIKit also lays out views outside a window (a list sizes a cell before it shows it).
            guard inWindow, cameIn || asked else { return }
            let came = cameIn
            cameIn = false
            asked = false
            guard let turn else { return }
            MainActor.assumeIsolated { turn(came) }
        }
    }

    /// The delegate of the keyframe animations of one build of a view: tells the view's paint when
    /// one of them stops before its end. Core Animation says so when an animation is removed from
    /// its layer (also when it is the runner that removes it, for the next build) and when the
    /// layer leaves its window.
    final class AnimationsStopped: NSObject, CAAnimationDelegate {
        private weak var view: UIView?

        init(_ view: UIView) {
            self.view = view
        }

        func animationDidStop(_ anim: CAAnimation, finished flag: Bool) {
            guard !flag, let view else { return }
            MainActor.assumeIsolated { ViewPaint.existing(view)?.animationsStopped(view, from: self) }
        }
    }
}
