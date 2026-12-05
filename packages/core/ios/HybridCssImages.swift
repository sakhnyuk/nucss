internal import NitroModules
internal import NitroUIRenderer
internal import UIKit

/// The images of the stylesheet's table for the painter (`CssImages.nitro.ts`): the JS side gives each image's
/// loader by its index (`src/images.ts`); `ios/Paint/Images.swift` loads and draws them.
final class HybridCssImages: HybridCssImagesSpec {
  override init() throws {
    try super.init()
  }

  func setImage(index: Double, loader: (any HybridImageLoaderSpec)?) throws {
    MainActor.assumeIsolated { CssPaint.Images.set(Int(index), loader) }
  }

  func setCount(count: Double) throws {
    MainActor.assumeIsolated { CssPaint.Images.setCount(Int(count)) }
  }
}
