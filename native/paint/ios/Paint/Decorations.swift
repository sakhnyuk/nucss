// The decoration lines a label's attributes can't draw (CSS Text Decoration 4): with `text-decoration-thickness`,
// `text-underline-offset` or an overline, the painter draws every line of the text itself, in one shape layer over
// the label, from the lines TextKit lays the label's text out in (its attributed text, its width, its number of
// lines; UIKit centers the text vertically in the label's bounds).
//
// - underline: its top `text-underline-offset` below the alphabetic baseline (`auto`: the font's underline
//   position), `text-decoration-thickness` thick (`auto` / `from-font`: the font's underline thickness);
// - line-through: centered half the x-height above the baseline; overline: at the top of the font's ascent;
//   both as thick as the underline;
// - each line's used width (trailing spaces left out, as Chrome); the color `text-decoration-color`, else the
//   text's. `dashed` and `dotted` as a dash pattern; `double` as two lines a thickness apart; `wavy` solid (reported).
// A color transition of the lines jumps here (the layer's color is set at once).

internal import CoreText
internal import UIKit

extension CssPaint {
    @MainActor
    final class DecorationLines {
        let layer = CAShapeLayer()

        init() {
            layer.name = "css.decoration"
            // Over the text, under the outline.
            layer.zPosition = 600
        }

        /// Draws the lines of `label`'s text for `spec`, in `color`.
        func update(_ label: UILabel, spec: TextSpec, color: UIColor) {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            defer { CATransaction.commit() }
            if layer.superlayer !== label.layer { label.layer.addSublayer(layer) }
            layer.frame = label.bounds
            guard let text = label.attributedText, text.length > 0, label.bounds.width > 0 else {
                layer.path = nil
                return
            }
            let font = (text.attribute(.font, at: 0, effectiveRange: nil) as? UIFont) ?? label.font ?? .systemFont(ofSize: 17)
            let ct = font as CTFont
            let fontThickness = max(CTFontGetUnderlineThickness(ct), 0.5)
            let thickness: CGFloat = {
                switch spec.decorationThickness {
                case .number(let n)?: CGFloat(max(n, 0))
                case .em(let e)?: CGFloat(max(e, 0)) * font.pointSize
                default: fontThickness
                }
            }()
            // Core Text's underline position is the line's center below the baseline (negative); the top of it.
            let autoOffset = -CTFontGetUnderlinePosition(ct) - fontThickness / 2
            let offset: CGFloat = {
                switch spec.underlineOffset {
                case .number(let n)?: CGFloat(n)
                case .em(let e)?: CGFloat(e) * font.pointSize
                default: autoOffset
                }
            }()
            // The label's text laid out as UILabel does: its width, its lines, its breaking.
            let storage = NSTextStorage(attributedString: text)
            let manager = NSLayoutManager()
            let container = NSTextContainer(size: CGSize(width: label.bounds.width, height: .greatestFiniteMagnitude))
            container.lineFragmentPadding = 0
            container.maximumNumberOfLines = label.numberOfLines
            container.lineBreakMode = label.lineBreakMode
            manager.addTextContainer(container)
            storage.addLayoutManager(manager)
            manager.ensureLayout(for: container)
            let used = manager.usedRect(for: container)
            let top = max((label.bounds.height - used.height) / 2, 0)
            let path = CGMutablePath()
            let line = spec.decorationLine
            let doubled = spec.decorationStyle == CssTextDecorationStyle.double.rawValue
            var range = NSRange(location: 0, length: 0)
            var glyph = 0
            while glyph < manager.numberOfGlyphs {
                let fragment = manager.lineFragmentRect(forGlyphAt: glyph, effectiveRange: &range)
                let usedLine = manager.lineFragmentUsedRect(forGlyphAt: glyph, effectiveRange: nil)
                // The line's width without its trailing white space.
                var chars = manager.characterRange(forGlyphRange: range, actualGlyphRange: nil)
                let ns = storage.string as NSString
                while chars.length > 0, let scalar = Unicode.Scalar(ns.character(at: chars.location + chars.length - 1)),
                      CharacterSet.whitespacesAndNewlines.contains(scalar) {
                    chars.length -= 1
                }
                if chars.length > 0 {
                    let glyphs = manager.glyphRange(forCharacterRange: chars, actualCharacterRange: nil)
                    let ink = manager.boundingRect(forGlyphRange: glyphs, in: container)
                    let baseline = top + fragment.minY + manager.location(forGlyphAt: range.location).y
                    let x = ink.minX
                    let w = min(ink.width, usedLine.width)
                    func bar(_ y: CGFloat) {
                        path.addRect(CGRect(x: x, y: y, width: w, height: thickness))
                        if doubled { path.addRect(CGRect(x: x, y: y + thickness * 2, width: w, height: thickness)) }
                    }
                    if line & 1 != 0 { bar(baseline + offset) }
                    if line & 2 != 0 { bar(baseline - font.xHeight / 2 - thickness / 2) }
                    if line & 4 != 0 { bar(baseline - font.ascender) }
                }
                glyph = NSMaxRange(range)
            }
            layer.path = path
            layer.fillColor = color.resolvedColor(with: label.traitCollection).cgColor
            switch CssTextDecorationStyle(rawValue: spec.decorationStyle) {
            case .dashed?, .dotted?:
                // A dash pattern over the bars' outlines: drawn as strokes of the thickness instead of fills.
                layer.fillColor = nil
                layer.strokeColor = color.resolvedColor(with: label.traitCollection).cgColor
                layer.lineWidth = thickness
                layer.lineDashPattern = spec.decorationStyle == CssTextDecorationStyle.dotted.rawValue
                    ? [NSNumber(value: Double(thickness)), NSNumber(value: Double(thickness))]
                    : [NSNumber(value: Double(thickness * 3)), NSNumber(value: Double(thickness * 2))]
                layer.path = Self.centerLines(of: path, thickness: thickness)
            default:
                layer.strokeColor = nil
                layer.lineDashPattern = nil
            }
        }

        func remove() {
            layer.removeFromSuperlayer()
        }

        /// The bars of `path` (rectangles) as their center lines, for a dashed stroke.
        private static func centerLines(of path: CGPath, thickness: CGFloat) -> CGPath {
            let out = CGMutablePath()
            var points: [CGPoint] = []
            path.applyWithBlock { e in
                let el = e.pointee
                switch el.type {
                case .moveToPoint: points = [el.points[0]]
                case .addLineToPoint: points.append(el.points[0])
                case .closeSubpath:
                    if points.count >= 4 {
                        let xs = points.map(\.x), ys = points.map(\.y)
                        let y = (ys.min()! + ys.max()!) / 2
                        out.move(to: CGPoint(x: xs.min()!, y: y))
                        out.addLine(to: CGPoint(x: xs.max()!, y: y))
                    }
                default: break
                }
            }
            return out
        }
    }
}
