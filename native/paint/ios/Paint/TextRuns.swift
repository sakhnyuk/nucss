// Styled runs inside a text (nested texts) on a label: the engine's `-nuc-runs` value laid over ranges of the label's
// string.
//
// A run is an inline box as far as one attributed string can draw it: per range its color, font (family, size,
// weight, style, width, variants, features, variations — resolved by the same `TextSpec.font` as the text's own,
// so one matcher serves both), letter spacing, `text-transform`, underline and line-through with their color,
// a background and an opacity. The paragraph's own styles (alignment, line height, line clamp, wrapping, indent,
// hyphens) are the text's: one paragraph style for the whole string. See docs/TEXT.md for what a run can't take.

internal import UIKit

extension CssPaint {
    /// A text's runs laid over a label's string: the engine's `runs` value (`TextRuns`, WireValues.swift) into
    /// attributes by range.
    enum RunText {
        /// The label's string with the text's attributes, and each span's own over its range.
        ///
        /// - `base`: the text's attributes (`LabelText.apply` made them); `spec`: the text's styles, which a span's
        ///   are laid over; `platformFont`: the label's own font, what a style nobody sets falls back to.
        static func attributed(_ runs: TextRuns, source: String, base: [NSAttributedString.Key: Any], spec: TextSpec,
                               platformFont: UIFont, traits: UITraitCollection, inkOverride: UIColor?,
                               map: inout [ShownPiece]) -> NSAttributedString {
            let string = source as NSString
            let out = NSMutableAttributedString()
            var at = 0
            map = []
            // What is outside every span: the text's own.
            func plain(to end: Int) {
                guard end > at else { return }
                let from = out.length
                out.append(NSAttributedString(string: spec.text(string.substring(with: NSRange(location: at, length: end - at))), attributes: base))
                map.append(ShownPiece(shown: from, shownEnd: out.length, source: at, sourceEnd: end))
                at = end
            }
            for span in runs.spans {
                // The engine's ranges are of the string the label's class gave it; a label whose string changed
                // since (a prop not applied yet) is still drawn whole.
                let start = min(max(span.start, at), string.length)
                let end = min(span.end, string.length)
                guard end > start else { continue }
                plain(to: start)
                var own = spec
                var attributes = base
                var color: StyleValue?
                var background: StyleValue?
                var opacity: CGFloat = 1
                var touched: Set<UInt16> = []
                for r in span.styles {
                    touched.insert(r.id)
                    switch r.id {
                    case SID.color: color = r.value == .null ? nil : r.value
                    case SID.backgroundColor: background = r.value == .null ? nil : r.value
                    case SID.opacity:
                        if case .number(let n) = r.value { opacity = CGFloat(min(max(n, 0), 1)) }
                    default: _ = own.set(r.id, r.value)
                    }
                }
                let font = own.font(base: platformFont, category: traits.preferredContentSizeCategory)
                attributes[.font] = font
                if inkOverride == nil, let c = color.flatMap(ColorRoles.color) {
                    attributes[.foregroundColor] = UIColor(cgColor: c.resolvedColor(with: traits).cgColor)
                }
                if touched.contains(SID.letterSpacing) || touched.contains(SID.fontSize) || touched.contains(SID.fontKerning) {
                    if let k = TextSpec.points(own.letterSpacing, font: font) {
                        attributes[.kern] = k
                    } else if own.kerning == CssFontKerning.none.rawValue {
                        attributes[.kern] = 0
                    } else {
                        attributes[.kern] = nil
                    }
                }
                if touched.contains(SID.textDecorationLine) || touched.contains(SID.textDecorationStyle) || touched.contains(SID.textDecorationColor) {
                    // A run's lines are UIKit's (the lines the painter draws itself are the paragraph's only).
                    let style = TextSpec.underlineStyle(own.decorationStyle)
                    attributes[.underlineStyle] = own.decorationLine & 1 != 0 ? style.rawValue : nil
                    attributes[.strikethroughStyle] = own.decorationLine & 2 != 0 ? style.rawValue : nil
                    let ink = own.decorationColor.flatMap(ColorRoles.color).map { UIColor(cgColor: $0.resolvedColor(with: traits).cgColor) }
                    attributes[.underlineColor] = own.decorationLine & 1 != 0 ? ink : nil
                    attributes[.strikethroughColor] = own.decorationLine & 2 != 0 ? ink : nil
                    if own.decorationLine & 4 != 0 { CssPaint.report("an overline on a nested Text isn't drawn") }
                }
                if let b = background.flatMap(ColorRoles.color) {
                    attributes[.backgroundColor] = UIColor(cgColor: b.resolvedColor(with: traits).cgColor)
                }
                if opacity < 1 {
                    // An inline box's opacity, as the alpha of what the run draws: equal to CSS's group opacity
                    // wherever its glyphs don't overlap.
                    for key in [NSAttributedString.Key.foregroundColor, .backgroundColor, .underlineColor, .strikethroughColor] {
                        if let c = attributes[key] as? UIColor {
                            attributes[key] = c.withAlphaComponent(c.cgColor.alpha * opacity)
                        }
                    }
                }
                let from = out.length
                out.append(NSAttributedString(string: own.text(string.substring(with: NSRange(location: start, length: end - start))), attributes: attributes))
                map.append(ShownPiece(shown: from, shownEnd: out.length, source: start, sourceEnd: end))
                at = end
            }
            plain(to: string.length)
            return out
        }

        /// A piece of the shown string and the piece of the source string it was made from (`text-transform` can
        /// change a piece's length): for a touch, which counts characters of the source.
        struct ShownPiece {
            var shown: Int
            var shownEnd: Int
            var source: Int
            var sourceEnd: Int
        }

        /// The names of the style codes a run most often declares for nothing, for the report.
        private static let names: [UInt16: String] = [
            0: "display", 1: "position", 13: "width", 14: "height", 20: "padding", 21: "padding", 22: "padding", 23: "padding",
            24: "margin", 25: "margin", 26: "margin", 27: "margin", 41: "border", 42: "border", 43: "border", 44: "border",
            49: "border-radius", 50: "border-radius", 51: "border-radius", 52: "border-radius", 55: "text-align",
            56: "line-clamp", 59: "transform", 60: "transition", 66: "line-height", 76: "box-shadow", 103: "text-shadow",
            114: "white-space", 117: "text-overflow", 118: "text-indent", 119: "text-underline-offset",
            120: "text-decoration-thickness", 171: "animation",
        ]

        /// Tells, once each in a debug build, what a run declares and doesn't take.
        static func reportDropped(_ runs: TextRuns) {
            for code in runs.dropped {
                let name = names[code].map { "`\($0)`" } ?? "a property (style \(code))"
                CssPaint.report("\(name) on a nested Text does nothing: a run inside a text takes text styles only (docs/TEXT.md)")
            }
        }
    }
}
