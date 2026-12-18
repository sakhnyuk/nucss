internal import NitroModules
internal import NitroUIRenderer
internal import UIKit

/// Wraps NitroUI's `HybridImageLoaderSpec` behind the platform-neutral `CssImageLoader` contract.
private final class NitroImageLoader: CssImageLoader {
  let spec: any HybridImageLoaderSpec

  init(_ spec: any HybridImageLoaderSpec) {
    self.spec = spec
  }

  func isSameLoader(as other: any CssImageLoader) -> Bool {
    (other as? NitroImageLoader).map { $0.spec === spec } ?? false
  }

  func loadImage(_ completion: @escaping @Sendable (UIImage?, String?) -> Void) {
    do {
      let promise = try spec.loadImage()
      promise.addOnResolvedListener { image in
        completion((image as? any NativeImage)?.uiImage, nil)
      }
      promise.addOnRejectedListener { error in
        completion(nil, "can't be loaded (\(error)); a new SVG shows after the app is built again")
      }
    } catch {
      completion(nil, "can't be loaded (\(error))")
    }
  }
}

/// The images of the stylesheet's table for the painter (`CssImages.nitro.ts`): the JS side gives each image's
/// loader by its index (`src/images.ts`); `ios/Paint/Images.swift` loads and draws them.
final class HybridCssImages: HybridCssImagesSpec {
  override init() throws {
    try super.init()
  }

  func setImage(index: Double, loader: (any HybridImageLoaderSpec)?) throws {
    MainActor.assumeIsolated { CssPaint.Images.set(Int(index), loader.map(NitroImageLoader.init)) }
  }

  func setCount(count: Double) throws {
    MainActor.assumeIsolated { CssPaint.Images.setCount(Int(count)) }
  }
}
