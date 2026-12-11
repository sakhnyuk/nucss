// A transition of a text's `color` on UIKit. CSS interpolates the color; a `UILabel`'s text color
// is not a layer property Core Animation can animate. So while the color changes, what the label
// draws in its color — glyphs and their decorations — is the mask of a layer whose
// `backgroundColor` Core Animation animates, in the render server, with the transition's curve;
// the label itself draws that color clear meanwhile, and takes the new color when the animation
// ends.
//
// The mask is found without knowing how the label draws: it is drawn twice, its color white and
// then black, and the difference of the two is exactly the coverage of what it draws in its
// color — everything else is the same in both and cancels out.
//
// The view is NitroUI's label with this package's text styles laid over it (`LabelText`), so the
// color is switched through `LabelText.inkOverride`; the mask is made again when NitroUI rebuilds
// the label's text or the label gets a new size during the transition. `text-decoration-color`
// has a layer of its own, masked by the decoration lines alone (found the same way, the lines
// drawn white and then black).

internal import UIKit

extension CssPaint {
    /// The layer of a running color transition over a label.
    @MainActor
    final class ColorOverlay {
        let layer = CALayer()
        let mask = CALayer()
        /// Counts the animations added: an animation that ends after a newer one began is ignored.
        var generation = 0

        init() {
            layer.name = "css.color"
            // Above the label's own drawing and the box's layers.
            layer.zPosition = 600
            layer.mask = mask
        }

        /// The color it shows now.
        var onScreen: CGColor? {
            (layer.presentation() ?? layer).backgroundColor
        }
    }

    /// A `CAAnimationDelegate` that calls back once (Core Animation keeps its delegate strongly).
    final class AnimationEnd: NSObject, CAAnimationDelegate {
        private let done: @MainActor (Bool) -> Void

        init(_ done: @escaping @MainActor (Bool) -> Void) {
            self.done = done
        }

        func animationDidStop(_ anim: CAAnimation, finished flag: Bool) {
            let done = self.done
            MainActor.assumeIsolated { done(flag) }
        }
    }

    @MainActor
    enum TextColor {
        /// The color the label draws its text in now: a running transition's, else its own.
        static func onScreen(_ label: UILabel, paint: ViewPaint) -> CGColor {
            paint.colorOverlay?.onScreen ?? own(label, paint: paint)
        }

        /// The color the label's text has by its styles: the CSS `color`, else the label's own.
        static func own(_ label: UILabel, paint: ViewPaint) -> CGColor {
            let c = paint.text?.inkColor(label) ?? label.textColor ?? .label
            return c.resolvedColor(with: label.traitCollection).cgColor
        }

        /// Makes the label draw its text in `color` now (`nil`: its own color again).
        private static func setInk(_ label: UILabel, paint: ViewPaint, _ color: UIColor?) {
            let text = paint.textForInk()
            text.inkOverride = color
            text.apply(label)
            label.layoutIfNeeded()
            label.layer.displayIfNeeded()
        }

        /// Animates the label's color from `from` to its own with transition `t`.
        static func transition(_ label: UILabel, paint: ViewPaint, from: CGColor, _ t: TransitionSpec) {
            // The label's own color first: the mask is of what it draws in it.
            if paint.colorOverlay != nil { paint.text?.inkOverride = nil }
            let to = own(label, paint: paint)
            guard label.bounds.width > 0, label.bounds.height > 0, !TransitionRunner.same(from, to),
                  let mask = coverage(label, paint: paint) else {
                finish(label, paint: paint)
                return
            }
            let overlay = paint.colorOverlay ?? ColorOverlay()
            paint.colorOverlay = overlay
            place(overlay, on: label, mask: mask)
            overlay.layer.backgroundColor = to
            // The label's own color is drawn clear while the layer shows it.
            setInk(label, paint: paint, .clear)
            overlay.generation += 1
            let generation = overlay.generation
            let a = TransitionRunner.animation(key: "backgroundColor", from: from, to: to, t, layer: overlay.layer, scalar: nil)
            a.delegate = AnimationEnd { [weak label, weak paint] _ in
                guard let label, let paint, paint.colorOverlay === overlay, overlay.generation == generation else { return }
                finish(label, paint: paint)
            }
            overlay.layer.add(a, forKey: "css.backgroundColor")
        }

        private static func place(_ overlay: ColorOverlay, on label: UILabel, mask: CGImage) {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            overlay.layer.frame = label.bounds
            overlay.mask.frame = label.bounds
            overlay.mask.contents = mask
            overlay.mask.contentsScale = label.traitCollection.displayScale
            if overlay.layer.superlayer !== label.layer { label.layer.addSublayer(overlay.layer) }
            CATransaction.commit()
        }

        /// The color layer of the label, made (and the label's own color drawn clear) if it has
        /// none: for a keyframe animation of `color`. `nil` when the label draws nothing.
        static func overlay(_ label: UILabel, paint: ViewPaint) -> ColorOverlay? {
            if let o = paint.colorOverlay { return o }
            guard label.bounds.width > 0, label.bounds.height > 0, let mask = coverage(label, paint: paint) else { return nil }
            let overlay = ColorOverlay()
            paint.colorOverlay = overlay
            place(overlay, on: label, mask: mask)
            overlay.layer.backgroundColor = own(label, paint: paint)
            setInk(label, paint: paint, .clear)
            return overlay
        }

        /// The label's text or size changed while its color animates: the mask is made again for
        /// what it draws now, and the animation goes on.
        static func refresh(_ label: UILabel, paint: ViewPaint) {
            guard let overlay = paint.colorOverlay else { return }
            paint.text?.inkOverride = nil
            guard label.bounds.width > 0, label.bounds.height > 0, let mask = coverage(label, paint: paint) else {
                finish(label, paint: paint)
                return
            }
            place(overlay, on: label, mask: mask)
            setInk(label, paint: paint, .clear)
        }

        /// Ends a running color transition at once: the label draws its own color again — unless
        /// a keyframe animation of its color still runs on the layer.
        static func finish(_ label: UILabel, paint: ViewPaint) {
            guard let overlay = paint.colorOverlay else { return }
            if paint.keyframeInk {
                overlay.layer.removeAnimation(forKey: "css.backgroundColor")
                paint.text?.inkOverride = nil
                overlay.layer.backgroundColor = own(label, paint: paint)
                paint.text?.inkOverride = .clear
                return
            }
            paint.colorOverlay = nil
            overlay.generation += 1
            overlay.layer.removeAllAnimations()
            overlay.layer.removeFromSuperlayer()
            setInk(label, paint: paint, nil)
        }

        // MARK: text-decoration-color

        /// The color the label draws its decoration lines in now: a running transition's, else
        /// their own.
        static func decorationOnScreen(_ label: UILabel, paint: ViewPaint) -> CGColor {
            paint.decorationOverlay?.onScreen ?? ownDecoration(label, paint: paint)
        }

        /// The color the decoration lines have by the styles.
        static func ownDecoration(_ label: UILabel, paint: ViewPaint) -> CGColor {
            let c = paint.text?.decorationInk(label) ?? label.textColor ?? .label
            return c.resolvedColor(with: label.traitCollection).cgColor
        }

        /// Makes the label draw its decoration lines in `color` now (`nil`: their own again).
        private static func setDecoration(_ label: UILabel, paint: ViewPaint, _ color: UIColor?) {
            let text = paint.textForInk()
            text.decorationOverride = color
            text.apply(label)
            label.layoutIfNeeded()
            label.layer.displayIfNeeded()
        }

        /// The decoration lines' color layer, made (and the lines drawn clear) if the label has
        /// none. `nil` when it draws no line.
        static func decorationOverlay(_ label: UILabel, paint: ViewPaint) -> ColorOverlay? {
            if let o = paint.decorationOverlay { return o }
            guard paint.text?.hasDecoration == true, label.bounds.width > 0, label.bounds.height > 0,
                  let mask = coverage(label, set: { setDecoration(label, paint: paint, $0) }) else { return nil }
            let overlay = ColorOverlay()
            overlay.layer.name = "css.decoration-color"
            // Above the text's own color layer.
            overlay.layer.zPosition = 601
            paint.decorationOverlay = overlay
            place(overlay, on: label, mask: mask)
            overlay.layer.backgroundColor = ownDecoration(label, paint: paint)
            setDecoration(label, paint: paint, .clear)
            return overlay
        }

        /// Animates the decoration lines' color from `from` to their own with transition `t`.
        static func decorationTransition(_ label: UILabel, paint: ViewPaint, from: CGColor, _ t: TransitionSpec) {
            if paint.decorationOverlay != nil { paint.text?.decorationOverride = nil }
            let to = ownDecoration(label, paint: paint)
            guard !TransitionRunner.same(from, to), let overlay = remask(label, paint: paint) else {
                finishDecoration(label, paint: paint)
                return
            }
            overlay.layer.backgroundColor = to
            overlay.generation += 1
            let generation = overlay.generation
            let a = TransitionRunner.animation(key: "backgroundColor", from: from, to: to, t, layer: overlay.layer, scalar: nil)
            a.delegate = AnimationEnd { [weak label, weak paint] _ in
                guard let label, let paint, paint.decorationOverlay === overlay, overlay.generation == generation else { return }
                // A keyframe animation of the lines' color may still run on the layer.
                if overlay.layer.animationKeys()?.contains(where: { $0.hasPrefix("css.anim.") }) == true { return }
                finishDecoration(label, paint: paint)
            }
            overlay.layer.add(a, forKey: "css.backgroundColor")
        }

        /// The decoration layer with its mask made again for what the label draws now.
        private static func remask(_ label: UILabel, paint: ViewPaint) -> ColorOverlay? {
            if let overlay = paint.decorationOverlay {
                paint.text?.decorationOverride = nil
                guard paint.text?.hasDecoration == true, label.bounds.width > 0, label.bounds.height > 0,
                      let mask = coverage(label, set: { setDecoration(label, paint: paint, $0) }) else { return nil }
                place(overlay, on: label, mask: mask)
                setDecoration(label, paint: paint, .clear)
                return overlay
            }
            return decorationOverlay(label, paint: paint)
        }

        /// The label's text or size changed while its decoration lines' color animates.
        static func refreshDecoration(_ label: UILabel, paint: ViewPaint) {
            guard paint.decorationOverlay != nil else { return }
            if remask(label, paint: paint) == nil { finishDecoration(label, paint: paint) }
        }

        /// The decoration lines in their own color again.
        static func finishDecoration(_ label: UILabel, paint: ViewPaint) {
            guard let overlay = paint.decorationOverlay else { return }
            paint.decorationOverlay = nil
            overlay.generation += 1
            overlay.layer.removeAllAnimations()
            overlay.layer.removeFromSuperlayer()
            setDecoration(label, paint: paint, nil)
        }

        /// The coverage of what the label draws in its color, as an image whose alpha is that
        /// coverage: the label drawn white minus the label drawn black.
        static func coverage(_ label: UILabel, paint: ViewPaint) -> CGImage? {
            coverage(label) { setInk(label, paint: paint, $0) }
        }

        /// The coverage of what the label draws in the color `set` switches: drawn with it white
        /// minus drawn with it black.
        static func coverage(_ label: UILabel, set: (UIColor?) -> Void) -> CGImage? {
            set(.white)
            let white = render(label)
            set(.black)
            let black = render(label)
            set(nil)
            guard let white, let black, white.count == black.count else { return nil }
            let scale = label.traitCollection.displayScale
            let w = Int((label.bounds.width * scale).rounded(.up)), h = Int((label.bounds.height * scale).rounded(.up))
            var out = [UInt8](repeating: 0, count: w * h * 4)
            var any = false
            for i in stride(from: 0, to: min(out.count, white.count), by: 4) {
                // Premultiplied: a pixel covered by α of the color differs by α in every channel.
                let d = max(Int(white[i]) - Int(black[i]), Int(white[i + 1]) - Int(black[i + 1]), Int(white[i + 2]) - Int(black[i + 2]), 0)
                if d > 0 { any = true }
                let a = UInt8(min(d, 255))
                out[i] = a; out[i + 1] = a; out[i + 2] = a; out[i + 3] = a
            }
            guard any else { return nil }
            let provider = CGDataProvider(data: Data(out) as CFData)
            return provider.flatMap {
                CGImage(width: w, height: h, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: w * 4,
                        space: CGColorSpaceCreateDeviceRGB(),
                        bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue),
                        provider: $0, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
            }
        }

        /// The label's own drawing into RGBA bytes at its scale (premultiplied, top-left origin):
        /// its layer without the overlay.
        static func render(_ label: UILabel) -> [UInt8]? {
            let scale = label.traitCollection.displayScale
            let w = Int((label.bounds.width * scale).rounded(.up)), h = Int((label.bounds.height * scale).rounded(.up))
            guard w > 0, h > 0 else { return nil }
            var bytes = [UInt8](repeating: 0, count: w * h * 4)
            let ok = bytes.withUnsafeMutableBytes { raw -> Bool in
                guard let ctx = CGContext(data: raw.baseAddress, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4,
                                          space: CGColorSpaceCreateDeviceRGB(),
                                          bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return false }
                ctx.translateBy(x: 0, y: CGFloat(h))
                ctx.scaleBy(x: scale, y: -scale)
                ctx.translateBy(x: -label.bounds.minX, y: -label.bounds.minY)
                // The text alone: the label draws it into its own layer's contents.
                UIGraphicsPushContext(ctx)
                label.drawText(in: label.bounds)
                UIGraphicsPopContext()
                return true
            }
            return ok ? bytes : nil
        }
    }
}
