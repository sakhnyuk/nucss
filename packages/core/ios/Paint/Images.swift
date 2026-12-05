// The images of the stylesheet's table (`url()` in `background-image` and `mask-image`), for the painter: the
// loaders the app's bundle registered (`HybridCssImages`), each loaded once, and its tiles drawn at the sizes the
// layers ask for. A layer whose image isn't there yet draws nothing and is drawn again when it arrives.
//
// An image is NitroUI's (`ImageLoader.loadImage`, a `NativeImage`): from the app's asset catalog, where an SVG keeps
// its vector data, so a tile drawn larger than the file's own size stays sharp.

internal import NitroModules
internal import NitroUIRenderer
internal import UIKit

extension CssPaint {
    @MainActor
    enum Images {
        private static var loaders: [Int: any HybridImageLoaderSpec] = [:]
        private static var loaded: [Int: UIImage] = [:]
        /// Bumped when an index gets another loader: a load that ends after it is dropped.
        private static var generation: [Int: Int] = [:]
        /// The views whose layers wait for an image, drawn again when it arrives.
        private static var waiting: [Int: NSHashTable<UIView>] = [:]
        /// Tiles drawn, by image, size, scale and mode.
        private static let tiles = NSCache<NSString, CGImage>()

        /// Gives the table's image at `index` its loader (`nil`: none) and starts loading it.
        static func set(_ index: Int, _ loader: (any HybridImageLoaderSpec)?) {
            if let old = loaders[index], let loader, old === loader { return }
            loaders[index] = loader
            loaded[index] = nil
            generation[index, default: 0] += 1
            tiles.removeAllObjects()
            if loader != nil { load(index) }
        }

        /// The table has `count` images: the ones after are forgotten.
        static func setCount(_ count: Int) {
            for index in loaders.keys where index >= count {
                loaders[index] = nil
                loaded[index] = nil
                generation[index, default: 0] += 1
            }
            tiles.removeAllObjects()
        }

        private static func load(_ index: Int) {
            guard let loader = loaders[index] else { return }
            let started = generation[index, default: 0]
            let done: @Sendable (UIImage?, String?) -> Void = { image, problem in
                DispatchQueue.main.async {
                    MainActor.assumeIsolated {
                        guard generation[index, default: 0] == started else { return }
                        if let problem { CssPaint.report("image \(index) of the stylesheet: \(problem)") }
                        guard let image else { return }
                        loaded[index] = image
                        redraw(index)
                    }
                }
            }
            do {
                let promise = try loader.loadImage()
                promise.addOnResolvedListener { image in
                    done((image as? any NativeImage)?.uiImage, nil)
                }
                promise.addOnRejectedListener { error in
                    done(nil, "can't be loaded (\(error)); a new SVG shows after the app is built again")
                }
            } catch {
                done(nil, "can't be loaded (\(error))")
            }
        }

        /// The views waiting for `index`: their layers drawn again.
        private static func redraw(_ index: Int) {
            guard let views = waiting.removeValue(forKey: index) else { return }
            for view in views.allObjects {
                ViewPaint.existing(view)?.box?.paintLayers(view)
            }
        }

        /// A tile of image `index` of `size` pt at `scale` pixels per pt; its luminance as alpha when `luminance`
        /// (`mask-mode: luminance`). `nil` while the image isn't there: `view` is drawn again when it arrives.
        static func tile(_ index: Int, size: CGSize, scale: CGFloat, luminance: Bool, for view: UIView?) -> CGImage? {
            guard let image = loaded[index] else {
                if let view {
                    // Stored back explicitly: `waiting[index, default: …].add(view)` would add the view to a table
                    // the dictionary never keeps (a method call on a class goes through the subscript's getter), and
                    // a view that asked before its image arrived was never drawn again.
                    let views = waiting[index] ?? .weakObjects()
                    views.add(view)
                    waiting[index] = views
                }
                if loaders[index] == nil {
                    CssPaint.report("image \(index) of the stylesheet has no loader: images ship with a .css file the bundler plugin compiles")
                }
                return nil
            }
            let key = "\(index)|\(size.width)|\(size.height)|\(scale)|\(luminance)" as NSString
            if let tile = tiles.object(forKey: key) { return tile }
            let format = UIGraphicsImageRendererFormat()
            format.scale = scale
            format.opaque = false
            // The image drawn at the tile's size: an image with vector data is drawn from it.
            let drawn = UIGraphicsImageRenderer(size: size, format: format).image { _ in
                image.draw(in: CGRect(origin: .zero, size: size))
            }
            guard var cg = drawn.cgImage else { return nil }
            if luminance, let l = luminanceAlpha(cg) { cg = l }
            tiles.setObject(cg, forKey: key)
            return cg
        }

        /// An image whose alpha is the source's luminance times its alpha (CSS Masking 1 §7.1, sRGB coefficients
        /// on the color as stored).
        private static func luminanceAlpha(_ image: CGImage) -> CGImage? {
            let (w, h) = (image.width, image.height)
            var bytes = [UInt8](repeating: 0, count: w * h * 4)
            let space = CGColorSpaceCreateDeviceRGB()
            let info = CGImageAlphaInfo.premultipliedLast.rawValue
            let drew = bytes.withUnsafeMutableBytes { raw -> Bool in
                guard let ctx = CGContext(data: raw.baseAddress, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4,
                                          space: space, bitmapInfo: info) else { return false }
                ctx.draw(image, in: CGRect(x: 0, y: 0, width: w, height: h))
                return true
            }
            guard drew else { return nil }
            for i in stride(from: 0, to: bytes.count, by: 4) {
                // Premultiplied: the luminance of the premultiplied color is luminance × alpha already.
                let l = 0.2125 * Double(bytes[i]) + 0.7154 * Double(bytes[i + 1]) + 0.0721 * Double(bytes[i + 2])
                let v = UInt8(min(255, max(0, l.rounded())))
                bytes[i] = v; bytes[i + 1] = v; bytes[i + 2] = v; bytes[i + 3] = v
            }
            return bytes.withUnsafeMutableBytes { raw in
                CGContext(data: raw.baseAddress, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4,
                          space: space, bitmapInfo: info)?.makeImage()
            }
        }
    }
}
