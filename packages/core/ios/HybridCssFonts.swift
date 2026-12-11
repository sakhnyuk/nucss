internal import Foundation
internal import NitroModules

/// The faces of the stylesheet's `@font-face` rules for the painter (`CssFonts.nitro.ts`): the JS side registers
/// each `.css` file's faces (`src/fonts.ts`); `ios/Paint/Fonts.swift` keeps them, loads the files and gives a text
/// its font.
final class HybridCssFonts: HybridCssFontsSpec {
  override init() throws {
    try super.init()
    MainActor.assumeIsolated { NitroCssHost.install() }
  }

  func setFaces(file: String, faces: String) throws {
    MainActor.assumeIsolated { CssPaint.Fonts.setFaces(file: file, json: faces) }
  }

  func registerData(name: String, base64: String) throws {
    guard let bytes = Data(base64Encoded: base64), MainActor.assumeIsolated({ CssPaint.Fonts.registerData(name: name, bytes: bytes) }) else {
      throw RuntimeError("nucss: \(name) is not a TrueType or OpenType font.")
    }
  }
}
