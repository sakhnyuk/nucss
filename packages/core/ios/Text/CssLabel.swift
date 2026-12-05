// Copied from NitroUI (MIT, Margelo): packages/nitro-ui-renderer/Sources/NitroUIRenderer/Components/LabelView.swift
// at 15814d51d052, with the type of the alignment renamed. See docs/internals/NITRO-UI.md, "Copied code".
// NitroUI is Copyright (c) 2026 Margelo, MIT: the licence is in this package's THIRD-PARTY-NOTICES.md.

internal import UIKit

/// The label of a text with runs (`HybridCssRichText`): NitroUI's `LabelView`, which this package can't use for a
/// class of its own (it is internal to NitroUI).
final class CssLabel: UILabel {
  var paragraphAlignment: CssTextAlignment?
  var resolvedParagraphAlignment: NSTextAlignment {
    switch paragraphAlignment {
    case .center: return .center
    case .start: return effectiveUserInterfaceLayoutDirection == .rightToLeft ? .right : .left
    case .end: return effectiveUserInterfaceLayoutDirection == .rightToLeft ? .left : .right
    case .justify: return .justified
    case nil: return .natural
    }
  }

  var contentInsets: UIEdgeInsets = .zero {
    didSet {
      guard contentInsets != oldValue else { return }
      setNeedsDisplay()
    }
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    let alignment = resolvedParagraphAlignment
    if textAlignment != alignment { textAlignment = alignment }
  }

  override func drawText(in rect: CGRect) {
    let contentRect = rect.inset(by: contentInsets)
    super.drawText(in: contentRect)
  }
}
