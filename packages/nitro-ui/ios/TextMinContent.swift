internal import Foundation
internal import UIKit

/// The engine's `nuc_node_set_min_content`.
@_silgen_name("nuc_node_set_min_content")
private func nuc_node_set_min_content(
  _ node: OpaquePointer?, _ context: UnsafeMutableRawPointer?,
  _ callback: (@convention(c) (UnsafeMutableRawPointer?) -> Float)?)

/// A text's min-content width for the engine: the width of its widest unbreakable run (CSS Text 3
/// §5: no line break opportunity inside it, found by the Unicode line breaking algorithm through
/// `CFStringTokenizer`), measured with the text's own attributes, its trailing white space left
/// out (it hangs, §4.1.2). NitroUI's measure contract can only ask for a size in a given space.
enum TextMinContent {
  /// Gives the engine the label's min-content width from now on. The label lives as long as its
  /// node (both belong to the same NitroUI view), as NitroUI's own measure context does.
  static func track(_ label: UILabel, node: OpaquePointer?) {
    let context = Unmanaged.passUnretained(label).toOpaque()
    nuc_node_set_min_content(node, context) { context in
      guard let context else { return 0 }
      let label = Unmanaged<UILabel>.fromOpaque(context).takeUnretainedValue()
      return MainActor.assumeIsolated { Float(TextMinContent.width(of: label)) }
    }
  }

  /// The widest unbreakable run of the label's text, in points.
  @MainActor
  static func width(of label: UILabel) -> CGFloat {
    let text: NSAttributedString
    if let attributed = label.attributedText, attributed.length > 0 {
      text = attributed
    } else if let plain = label.text, !plain.isEmpty {
      text = NSAttributedString(string: plain, attributes: [.font: label.font as Any])
    } else {
      return 0
    }
    let string = text.string as NSString
    let tokenizer = CFStringTokenizerCreate(
      nil, string, CFRange(location: 0, length: string.length), kCFStringTokenizerUnitLineBreak, nil)
    var widest: CGFloat = 0
    while CFStringTokenizerAdvanceToNextToken(tokenizer).rawValue != 0 {
      let range = CFStringTokenizerGetCurrentTokenRange(tokenizer)
      var run = NSRange(location: range.location, length: range.length)
      // Trailing white space hangs: it takes no room at the end of a line.
      while run.length > 0,
            let scalar = UnicodeScalar(string.character(at: run.location + run.length - 1)),
            CharacterSet.whitespacesAndNewlines.contains(scalar) {
        run.length -= 1
      }
      guard run.length > 0 else { continue }
      let width = text.attributedSubstring(from: run).boundingRect(
        with: CGSize(width: CGFloat.greatestFiniteMagnitude, height: CGFloat.greatestFiniteMagnitude),
        options: [.usesLineFragmentOrigin, .usesFontLeading], context: nil
      ).width
      widest = max(widest, width)
    }
    // As UIKit sizes a label: up to the next whole point's fraction the screen can show.
    let scale = label.traitCollection.displayScale > 0 ? label.traitCollection.displayScale : 1
    return (widest * scale).rounded(.up) / scale
  }
}
