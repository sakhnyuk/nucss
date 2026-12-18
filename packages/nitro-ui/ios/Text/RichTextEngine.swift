internal import Foundation
internal import NitroUIRenderer

/// The engine's `nuc_text_set_pieces` (nucss_engine.h): which pieces of a text's string are in which run.
@_silgen_name("nuc_text_set_pieces")
private func nuc_text_set_pieces(_ text: OpaquePointer?, _ pieces: UnsafeRawPointer?, _ count: Int)

/// What ties a text with runs (`HybridCssRichText`) to nucss's engine: the engine styles a run as an element
/// and needs to know which characters are its. Everything else of the class works without the engine.
enum RichTextEngine {
  /// `NUCPiece`: `{ uint32_t start, end; struct NLNode* run; }`.
  private struct Piece {
    var start: UInt32
    var end: UInt32
    var run: OpaquePointer?
  }

  private static func node(_ view: any HybridViewSpec) -> OpaquePointer? {
    OpaquePointer(bitPattern: UInt(view.layoutNodePtr.bitPattern))
  }

  static func setPieces(_ pieces: [TextPiece], of text: HybridCssRichText) {
    let list = pieces.map { Piece(start: UInt32($0.start), end: UInt32($0.end), run: node($0.run)) }
    list.withUnsafeBytes { nuc_text_set_pieces(node(text), $0.baseAddress, list.count) }
  }
}
