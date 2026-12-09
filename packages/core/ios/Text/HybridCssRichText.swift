// The label's props and its measure function are NitroUI's (MIT, Margelo), copied from
// packages/nitro-ui-renderer/Sources/NitroUIRenderer/Components/HybridLabel.swift at 15814d51d052: the prop rules in
// `rebuild`, the measure function and `setFrame`. See docs/internals/NITRO-UI.md, "Copied code".
// NitroUI is Copyright (c) 2026 Margelo, MIT: the licence is in this package's THIRD-PARTY-NOTICES.md.

internal import NitroLayout
internal import NitroModules
internal import NitroUIRenderer
internal import UIKit

/// The native side of `CssRichText` (src/CssRichText.nitro.ts): the label of a `Text` that has nested texts.
///
/// NitroUI's label takes one string and no children. This class owns a `UILabel` like it, with the same props and
/// the same measure function, and takes run children (`HybridCssTextRun`): it assembles the label's string from its
/// own `content` and theirs. Line breaking, truncation and drawing are the label's.
///
/// What depends on nucss's engine is not here: the runs' styles are laid over the label's string by the
/// package's painter, which learns the pieces through `RichTextEngine` (ios/Text/RichTextEngine.swift).
final class HybridCssRichText: HybridCssRichTextSpec, TextContentHolder {
  typealias AllowedChildrenType = HybridCssTextRun

  let view = CssLabel()
  let layoutNode = LayoutNode()
  var parentReference: (any HybridViewSpec)?
  var gestureRecognizers: [any HybridGestureRecognizerSpec] = []

  override init() throws {
    try super.init()
    // NitroUI's own labels make their node with a measure function (`LayoutNode(measure:)`, internal). A node made
    // with the public `LayoutNode()` gets its measure function through the layout provider contract itself.
    let context = Unmanaged.passUnretained(view).toOpaque()
    NLSetMeasureCallback(layoutNode.ref, context) { context, width, widthMode, height, heightMode in
      guard let context else { return NLSize(width: 0, height: 0) }
      let label = Unmanaged<CssLabel>.fromOpaque(context).takeUnretainedValue()
      let availableWidth = widthMode == NLMeasureUndefined ? CGFloat.greatestFiniteMagnitude : CGFloat(width)
      let availableHeight = heightMode == NLMeasureUndefined ? CGFloat.greatestFiniteMagnitude : CGFloat(height)
      let measured = label.sizeThatFits(CGSize(width: availableWidth, height: availableHeight))
      var measuredWidth = Float(measured.width)
      var measuredHeight = Float(measured.height)
      if widthMode == NLMeasureExactly {
        measuredWidth = width
      } else if widthMode == NLMeasureAtMost {
        measuredWidth = min(measuredWidth, width)
      }
      if heightMode == NLMeasureExactly {
        measuredHeight = height
      } else if heightMode == NLMeasureAtMost {
        measuredHeight = min(measuredHeight, height)
      }
      return NLSize(width: measuredWidth, height: measuredHeight)
    }
    nuc_node_set_element(layoutNode.ref, 2)
    TextMinContent.track(view, node: layoutNode.ref)
  }

  func setFrame(frame: Frame) throws {
    // The label draws its text inside the node's padding and border.
    let insets = NLGetInsets(layoutNode.ref)
    view.contentInsets = UIEdgeInsets(
      top: CGFloat(insets.top), left: CGFloat(insets.left), bottom: CGFloat(insets.bottom), right: CGFloat(insets.right))
    view.bounds.size = CGSize(width: frame.width, height: frame.height)
    view.center = CGPoint(x: frame.x + frame.width / 2, y: frame.y + frame.height / 2)
  }

  // MARK: Content

  var runs: [WeakRun] = []
  var content: [String] = [] {
    didSet { if content != oldValue { contentChanged() } }
  }
  /// The pieces of the label's string that are inside a run, as last assembled.
  private(set) var pieces: [TextPiece] = []
  /// The string as assembled. Kept here: the label's own `text` is what the painter last showed, which
  /// `text-transform` may have changed.
  private var string = ""

  /// The label's string, assembled again: a run's content changed, or a run came or went.
  func contentChanged() {
    let (assembled, pieces) = TextAssembly.assemble(self)
    self.pieces = pieces
    RichTextEngine.setPieces(pieces, of: self)
    guard assembled != string || needsTextUpdate else { return }
    string = assembled
    needsTextUpdate = true
    // Also outside a prop update (a child appended): the label has its text before the next layout.
    do { try rebuild() } catch { CssPaint.report("a text's props: \(error)") }
  }

  func appendChild(child: any HybridViewSpec) throws {
    try adopt(child, before: nil, parent: self)
  }

  func insertBefore(child: any HybridViewSpec, beforeChild: any HybridViewSpec) throws {
    if child === beforeChild { return }
    try adopt(child, before: beforeChild, parent: self)
  }

  func removeChild(child: any HybridViewSpec) throws {
    release(child)
  }

  // MARK: The label's props

  private var needsTextUpdate = true

  var color: Double = 0x0000_00ff { didSet { needsTextUpdate = true } }
  var fontSize: Double = 17 { didSet { needsTextUpdate = true } }
  var fontWeight: CssFontWeight = .regular { didSet { needsTextUpdate = true } }
  var font: String? { didSet { needsTextUpdate = true } }
  var lineHeight: Double? { didSet { needsTextUpdate = true } }
  var textAlign: CssTextAlignment? {
    get { view.paragraphAlignment }
    set {
      view.paragraphAlignment = newValue
      needsTextUpdate = true
    }
  }
  var numberOfLines: Double = 0 { didSet { needsTextUpdate = true } }
  var ellipsizeMode: CssEllipsizeMode = .tail { didSet { needsTextUpdate = true } }
  var lineCount: Double { Double(view.countLines()) }

  func afterUpdate() throws {
    try rebuild()
  }

  /// Builds the label's attributed text from its props, as NitroUI's label does in `afterUpdate`, and marks its
  /// node for a new measurement.
  private func rebuild() throws {
    guard needsTextUpdate else { return }
    guard fontSize.isFinite && fontSize > 0 else {
      throw RuntimeError("fontSize must be a positive, finite number.")
    }
    guard let lines = Int(exactly: numberOfLines), lines >= 0 else {
      throw RuntimeError("numberOfLines must be a nonnegative integer.")
    }
    guard let rgba = UInt32(exactly: color) else {
      throw RuntimeError("Text color must be an integer in 0xRRGGBBAA format.")
    }
    if let lineHeight {
      guard lineHeight.isFinite && lineHeight > 0 else {
        throw RuntimeError("lineHeight must be a positive, finite number.")
      }
    }
    let resolvedFont: UIFont
    if let font, let asset = Self.assetFont(name: font, size: fontSize) {
      resolvedFont = asset
    } else {
      resolvedFont = UIFont.systemFont(ofSize: fontSize, weight: Self.weight(fontWeight))
    }
    let textColor = UIColor(
      red: CGFloat((rgba >> 24) & 0xff) / 255, green: CGFloat((rgba >> 16) & 0xff) / 255,
      blue: CGFloat((rgba >> 8) & 0xff) / 255, alpha: CGFloat(rgba & 0xff) / 255)
    let paragraph = NSMutableParagraphStyle()
    paragraph.alignment = view.resolvedParagraphAlignment
    paragraph.lineBreakMode = ellipsizeMode == .tail ? .byTruncatingTail : .byClipping
    if let lineHeight {
      paragraph.minimumLineHeight = lineHeight
      paragraph.maximumLineHeight = lineHeight
    }
    let attributes: [NSAttributedString.Key: Any] = [
      .font: resolvedFont,
      .foregroundColor: textColor,
      .paragraphStyle: paragraph,
    ]
    let attributedText = NSAttributedString(string: string, attributes: attributes)
    view.font = resolvedFont
    view.textColor = textColor
    view.numberOfLines = lines
    view.lineBreakMode = paragraph.lineBreakMode
    view.attributedText = attributedText
    NLMarkDirty(layoutNode.ref)
    needsTextUpdate = false
  }

  private static func weight(_ weight: CssFontWeight) -> UIFont.Weight {
    switch weight {
    case .regular: .regular
    case .medium: .medium
    case .semibold: .semibold
    case .bold: .bold
    }
  }

  /// A font the app was built with (an imported .ttf / .otf in its asset catalog). NitroUI's own label also finds a
  /// font its dev server sent, in a registry of NitroUI's that another class can't read (docs/internals/NITRO-UI.md): such a
  /// font is not found here until the app is built again, and the system font is used, with a report.
  private static var descriptors: [String: CTFontDescriptor] = [:]
  private static func assetFont(name: String, size: CGFloat) -> UIFont? {
    if descriptors[name] == nil, let asset = NSDataAsset(name: name) {
      descriptors[name] = CTFontManagerCreateFontDescriptorFromData(asset.data as CFData)
    }
    guard let descriptor = descriptors[name] else {
      CssPaint.report("a text's font \(name) is not in the app's asset catalog (a font sent by the dev server needs an app build for a text with nested texts): the system font is used")
      return nil
    }
    return CTFontCreateWithFontDescriptor(descriptor, size, nil) as UIFont
  }
}
