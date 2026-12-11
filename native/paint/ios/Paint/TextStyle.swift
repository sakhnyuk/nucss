// Text styles on a UILabel: `color`, `font-size`, `font-weight`, `font-style`, `font-family`,
// `line-height`, `letter-spacing`, `text-align`, `text-decoration-*`, `text-transform`,
// `line-clamp`, `text-indent`, `hyphens`, `word-break`, the font variants, feature and variation
// settings, `font-width`, `font-optical-sizing`, `font-kerning`.
//
// NitroUI's `Text` is a `LabelView` (a UILabel subclass this package can't change) whose
// `HybridLabel.afterUpdate` sets `attributedText`, `font`, `textColor`, `numberOfLines` and
// `lineBreakMode` from its own props. The CSS styles are kept per view and laid over what NitroUI
// set: NitroUI's attributed text is the platform (its string is the source of `text-transform`, its
// attributes the defaults), and every style the CSS doesn't declare stays NitroUI's. When NitroUI
// sets the text again, `CssPaint.reapplyText` lays the styles over the new one.
//
// The decoration lines are UIKit's attributes, or, with `text-decoration-thickness`, `text-underline-offset` or an
// overline, the painter's own layer over the text's lines (`Decorations.swift`).
//
// Not drawn:
// - what a label would have to draw itself beside UIKit's text: inline runs, `wavy` decorations, `text-underline-position`,
//   a double underline's second line (drawn as UIKit's double), `text-wrap-mode: nowrap` with `text-overflow`, `text-wrap-style: balance`,
//   selectable text, `text-shadow` and `background-clip: text`;
// - breaking words longer than their line without a hyphen: it
//   changes the string with the label's width, which NitroUI measures;
// - `tab-size`, `word-spacing`, `vertical-align`. (Color transitions: ios/Motion/TextColor.swift.)

internal import CoreText
internal import UIKit

extension CssPaint {
    /// `text-indent` (`Numbers`: pt, `hanging`, `each-line`).
    struct TextIndent: Equatable {
        var points: Float = 0
        var hanging = false
        var eachLine = false

        init() {}

        init(_ n: [Float]) {
            points = n.first ?? 0
            hanging = n.count > 1 && n[1] != 0
            eachLine = n.count > 2 && n[2] != 0
        }

        /// The indents of a paragraph's first line and of its other lines. A negative indent
        /// would draw outside the content box, where a label can't: it is 0.
        func heads(first: Bool) -> (first: CGFloat, others: CGFloat) {
            let n = CGFloat(max(points, 0))
            let indented = first || eachLine
            return hanging ? (indented ? 0 : n, n) : (indented ? n : 0, 0)
        }
    }

    /// The text styles of a label.
    struct TextSpec: Equatable {
        var fontSize: StyleValue?
        var fontWeight: StyleValue?
        /// `font-style`: `normal` 0, `italic` 1.
        var fontStyle: UInt16 = 0
        var families: [FontFamily] = []
        /// `line-height`: a `Number` in pt or an `Em`; `nil` is the label's own.
        var lineHeight: StyleValue?
        /// `letter-spacing`: a `Number` in pt or an `Em`; `nil` is the label's own.
        var letterSpacing: StyleValue?
        /// `text-decoration-line` bits: underline 1, line-through 2, overline 4.
        var decorationLine: UInt16 = 0
        var decorationColor: StyleValue?
        /// `text-decoration-style`: solid 0, double 1, dotted 2, dashed 3, wavy 4.
        var decorationStyle: UInt16 = 0
        /// `text-decoration-thickness`: a `Number` in pt or an `Em`; `keyword(0)` is `from-font`; `nil` is `auto`.
        var decorationThickness: StyleValue?
        /// `text-underline-offset`: a `Number` in pt or an `Em`; `nil` is `auto`.
        var underlineOffset: StyleValue?
        /// `word-break`: normal 0, break-all 1, keep-all 2; `nil` is the label's own breaking.
        var wordBreak: UInt16?
        /// `hyphens`: none 0, manual 1, auto 2; `nil` is the label's own.
        var hyphens: UInt16?
        /// `text-transform`: none 0, uppercase 1, lowercase 2, capitalize 3.
        var transform: UInt16 = 0
        var indent = TextIndent()
        var variantNumeric: UInt16 = 0
        var variantCaps: UInt16 = 0
        var variantLigatures: UInt16 = 0
        var variantPosition: UInt16 = 0
        var featureSettings: [TagValue] = []
        var variationSettings: [TagValue] = []
        /// `font-width`, a percentage (100 is `normal`).
        var fontWidth: Float = 100
        /// `font-optical-sizing`: auto 0, none 1.
        var opticalSizing: UInt16 = 0
        /// `font-kerning`: auto 0, normal 1, none 2.
        var kerning: UInt16 = 0

        /// The styles it reads.
        static let styles: Set<UInt16> = [
            SID.fontSize, SID.fontWeight, SID.fontStyle, SID.fontFamily, SID.lineHeight, SID.letterSpacing,
            SID.textDecorationLine, SID.textDecorationColor, SID.textDecorationStyle, SID.wordBreak, SID.hyphens,
            SID.textTransform, SID.textIndent, SID.fontVariantNumeric, SID.fontVariantCaps, SID.fontVariantLigatures,
            SID.fontVariantPosition, SID.fontFeatureSettings, SID.fontVariationSettings, SID.fontWidth,
            SID.fontOpticalSizing, SID.fontKerning, SID.textDecorationThickness, SID.textUnderlineOffset,
        ]

        /// Text styles a label receives that aren't drawn here (reported once each).
        static let notDrawn: [UInt16: String] = [
            SID.textShadow: "text-shadow", SID.whiteSpaceCollapse: "white-space-collapse",
            SID.textWrapStyle: "text-wrap-style",
            SID.textUnderlinePosition: "text-underline-position", SID.tabSize: "tab-size", SID.wordSpacing: "word-spacing",
            SID.verticalAlign: "vertical-align", SID.overflowWrap: "overflow-wrap",
        ]

        /// Stores one style; `false` if `style` isn't one of the text's.
        mutating func set(_ style: UInt16, _ value: StyleValue) -> Bool {
            let v: StyleValue? = value == .null ? nil : value
            func keyword(_ d: UInt16) -> UInt16 {
                if case .keyword(let k)? = v { k } else { d }
            }
            func optionalKeyword() -> UInt16? {
                if case .keyword(let k)? = v { k } else { nil }
            }
            switch style {
            case SID.fontSize: fontSize = v
            case SID.fontWeight: fontWeight = v
            case SID.fontStyle: fontStyle = keyword(0)
            case SID.fontFamily:
                if case .families(let f)? = v { families = f } else { families = [] }
            case SID.lineHeight: lineHeight = v
            case SID.letterSpacing: letterSpacing = v
            case SID.textDecorationLine: decorationLine = keyword(0)
            case SID.textDecorationColor: decorationColor = v
            case SID.textDecorationStyle: decorationStyle = keyword(0)
            case SID.textDecorationThickness: decorationThickness = v
            case SID.textUnderlineOffset: underlineOffset = v
            case SID.wordBreak: wordBreak = optionalKeyword()
            case SID.hyphens: hyphens = optionalKeyword()
            case SID.textTransform: transform = keyword(0)
            case SID.textIndent:
                if case .numbers(let n)? = v { indent = TextIndent(n) } else { indent = TextIndent() }
            case SID.fontVariantNumeric: variantNumeric = keyword(0)
            case SID.fontVariantCaps: variantCaps = keyword(0)
            case SID.fontVariantLigatures: variantLigatures = keyword(0)
            case SID.fontVariantPosition: variantPosition = keyword(0)
            case SID.fontFeatureSettings:
                if case .tagValues(let t)? = v { featureSettings = t } else { featureSettings = [] }
            case SID.fontVariationSettings:
                if case .tagValues(let t)? = v { variationSettings = t } else { variationSettings = [] }
            case SID.fontWidth:
                if case .number(let n)? = v, n > 0 { fontWidth = n } else { fontWidth = 100 }
            case SID.fontOpticalSizing: opticalSizing = keyword(0)
            case SID.fontKerning: kerning = keyword(0)
            default: return false
            }
            return true
        }

        var italic: Bool { fontStyle == 1 }

        /// The decoration lines are drawn by the painter (`Decorations.swift`), not by UIKit: a thickness or an
        /// underline offset of the author's, or an overline, which UIKit's attributes can't give.
        var drawsOwnLines: Bool {
            decorationLine != 0 && (decorationThickness != nil || underlineOffset != nil || decorationLine & 4 != 0)
        }

        /// Whether it asks for another face than the label's own.
        var choosesFont: Bool {
            fontSize != nil || fontWeight != nil || italic || !families.isEmpty
        }

        /// The font over the label's own `base`: the family list resolved as CSS's font matching,
        /// then the variants, the features, the axes, the optical size and the kerning. A style
        /// the CSS doesn't set is the base font's.
        func font(base: UIFont, category: UIContentSizeCategory) -> UIFont {
            if let f = FontCache.font(self, base: base, category: category) { return f }
            var f = base
            if choosesFont {
                f = FontResolver.font(size: fontSize, weight: fontWeight, italic: italic, families: families,
                                      base: base, category: category, stretch: fontWidth)
            }
            f = FontFeatures.apply(self, to: f)
            FontCache.add(self, base: base, category: category, font: f)
            return f
        }

        /// A length of `line-height` or `letter-spacing` in pt for `font`: an `Em` is a multiple
        /// of the size the text is drawn with.
        static func points(_ v: StyleValue?, font: UIFont) -> CGFloat? {
            switch v {
            case .number(let n)?: CGFloat(n)
            case .em(let k)?: CGFloat(k) * font.pointSize
            default: nil
            }
        }

        /// The text as drawn: `text-transform` in the user's locale.
        func text(_ s: String) -> String {
            switch transform {
            case 1: return s.uppercased(with: .current)
            case 2: return s.lowercased(with: .current)
            case 3:
                // CSS: the first letter of each word in upper case, the rest as written.
                var out = ""
                var atWordStart = true
                for ch in s {
                    if ch.isLetter || ch.isNumber {
                        out += atWordStart ? String(ch).uppercased(with: .current) : String(ch)
                        atWordStart = false
                    } else {
                        out.append(ch)
                        atWordStart = ch.isWhitespace || ch == "-"
                    }
                }
                return out
            default: return s
            }
        }

        /// `text-decoration-style` → UIKit (`wavy` is drawn as `solid`: UIKit has no wavy line).
        static func underlineStyle(_ code: UInt16) -> NSUnderlineStyle {
            switch code {
            case 1: .double
            case 2: [.single, .patternDot]
            case 3: [.single, .patternDash]
            default: .single
            }
        }
    }

    /// The font of a text from its styles. A style the CSS doesn't set is the base font's.
    enum FontResolver {
        /// The CSS weights and the UIKit weights they are.
        static let cssWeights: [(css: Float, uikit: UIFont.Weight)] = [
            (100, .ultraLight), (200, .thin), (300, .light), (400, .regular), (500, .medium),
            (600, .semibold), (700, .bold), (800, .heavy), (900, .black),
        ]

        /// CSS 1–1000 → the nearest UIKit weight.
        static func cssWeight(_ n: Float) -> UIFont.Weight {
            cssWeights.min { abs($0.css - n) < abs($1.css - n) }!.uikit
        }

        /// A font's own weight.
        static func weight(of font: UIFont) -> UIFont.Weight {
            let t = font.fontDescriptor.object(forKey: .traits) as? [UIFontDescriptor.TraitKey: Any]
            return UIFont.Weight((t?[.weight] as? CGFloat) ?? 0)
        }

        /// The CSS weight nearest a UIKit weight.
        static func css(of w: UIFont.Weight) -> Float {
            cssWeights.min { abs($0.uikit.rawValue - w.rawValue) < abs($1.uikit.rawValue - w.rawValue) }!.css
        }

        static func styleWeight(_ style: UIFont.TextStyle, traits: UITraitCollection) -> UIFont.Weight {
            weight(of: UIFont.preferredFont(forTextStyle: style, compatibleWith: traits))
        }

        /// Whether `font` is the system font (whose face a weight picks), not a named family.
        static func isSystem(_ font: UIFont) -> Bool {
            font.fontName.hasPrefix(".") || font.familyName.hasPrefix(".")
        }

        /// The system font of a size and a weight,
        /// with the base font's size and weight where the CSS sets none.
        static func system(size: StyleValue?, weight: StyleValue?, base: UIFont, category: UIContentSizeCategory) -> UIFont {
            let traits = UITraitCollection(preferredContentSizeCategory: category)
            let sizeStyle: UIFont.TextStyle? = if case .textStyle(let t)? = size { TextStyles.style(t) ?? .body } else { nil }
            // "As the text style" for both: the system font of that style, exactly.
            if let sizeStyle {
                switch weight {
                case nil:
                    return UIFont.preferredFont(forTextStyle: sizeStyle, compatibleWith: traits)
                case .textStyle(let t)? where TextStyles.style(t) == sizeStyle:
                    return UIFont.preferredFont(forTextStyle: sizeStyle, compatibleWith: traits)
                default:
                    break
                }
            }
            let points: CGFloat = switch size {
            case .number(let n)?: CGFloat(max(n, 1))
            case .textStyle?: UIFont.preferredFont(forTextStyle: sizeStyle ?? .body, compatibleWith: traits).pointSize
            default: base.pointSize
            }
            let w: UIFont.Weight = switch weight {
            case .number(let n)?: cssWeight(n)
            case .textStyle(let t)?: styleWeight(TextStyles.style(t) ?? .body, traits: traits)
            default: sizeStyle.map { styleWeight($0, traits: traits) } ?? Self.weight(of: base)
            }
            return UIFont.systemFont(ofSize: points, weight: w)
        }

        /// The font of a text — of a label, or of one run of it — with its family list and style: the first
        /// family the host has — a family of the stylesheet's `@font-face` rules (`Fonts`: the face CSS's font
        /// matching picks for the weight, style and width), an installed family, else a generic family's system
        /// design — else the base font's family. Characters that family lacks fall through the rest of the list.
        /// A text style's size with a named family scales as the text style does (`UIFontMetrics`); a size in pt
        /// is final. `base` is what stands for whatever the CSS doesn't set: the label's own font.
        static func font(size: StyleValue?, weight: StyleValue?, italic: Bool, families: [FontFamily], base: UIFont,
                         category: UIContentSizeCategory, stretch: Float = 100) -> UIFont {
            let system = system(size: size, weight: weight, base: base, category: category)
            let asked = Asked(size: size, weight: weight, italic: italic, stretch: stretch, base: base, category: category)
            var chosen: UIFont?
            var face = false
            for (k, family) in families.enumerated() {
                if let f = resolve(family, system: system, asked: asked) {
                    face = f.face
                    chosen = fallingBack(f.font, to: families[(k + 1)...], asked: asked)
                    break
                }
            }
            var f: UIFont
            if let chosen {
                f = chosen
                // A face of `@font-face` is slanted where it has to be (`Fonts`): no italic sibling is looked for.
                if face { return f }
            } else if isSystem(base) {
                f = system
            } else {
                // The label's own named face, at the CSS size and weight.
                f = UIFont(descriptor: base.fontDescriptor.addingAttributes([
                    .traits: [UIFontDescriptor.TraitKey.weight: (weight == nil ? Self.weight(of: base) : Self.weight(of: system)).rawValue],
                ]), size: system.pointSize)
            }
            if italic, !f.fontDescriptor.symbolicTraits.contains(.traitItalic),
               let d = f.fontDescriptor.withSymbolicTraits(f.fontDescriptor.symbolicTraits.union(.traitItalic)) {
                f = UIFont(descriptor: d, size: f.pointSize)
            }
            return f
        }

        /// The CSS weight (1–1000) a text asks for.
        static func cssWeight(of weight: StyleValue?, size: StyleValue?, base: UIFont, category: UIContentSizeCategory) -> Int {
            if case .number(let n)? = weight { return Int(n) }
            let traits = UITraitCollection(preferredContentSizeCategory: category)
            var w = Self.weight(of: base)
            if case .textStyle(let t)? = weight {
                w = styleWeight(TextStyles.style(t) ?? .body, traits: traits)
            } else if case .textStyle(let t)? = size {
                w = styleWeight(TextStyles.style(t) ?? .body, traits: traits)
            }
            return Int(css(of: w))
        }

        /// What a text asks of a family.
        private struct Asked {
            let size: StyleValue?
            let weight: StyleValue?
            let italic: Bool
            let stretch: Float
            let base: UIFont
            let category: UIContentSizeCategory

            /// The request for a family's faces.
            var request: FontRequest {
                FontRequest(weight: Float(FontResolver.cssWeight(of: weight, size: size, base: base, category: category)),
                            italic: italic, stretch: stretch)
            }
        }

        /// `font` with the families after its own as the fonts it falls back to, character by character, before
        /// the system's own fallback: `@font-face` families (an icon font after a text font) and installed ones.
        /// `font` itself when none of them is such a family.
        private static func fallingBack(_ font: UIFont, to rest: ArraySlice<FontFamily>, asked: Asked) -> UIFont {
            var cascade: [UIFontDescriptor] = []
            for family in rest {
                guard case .named(let name) = family else { continue }
                if Fonts.declares(name) {
                    if let d = Fonts.descriptor(family: name, request: asked.request) { cascade.append(d) }
                } else if let installed = UIFont.familyNames.first(where: { $0.caseInsensitiveCompare(name) == .orderedSame }) {
                    cascade.append(UIFontDescriptor(fontAttributes: [.family: installed]))
                }
            }
            guard !cascade.isEmpty else { return font }
            return UIFont(descriptor: font.fontDescriptor.addingAttributes([.cascadeList: cascade]), size: font.pointSize)
        }

        /// The font of one family of the list, and whether it is a face of `@font-face`; `nil` for a family the
        /// host hasn't.
        private static func resolve(_ family: FontFamily, system: UIFont, asked: Asked) -> (font: UIFont, face: Bool)? {
            let (size, weight, base, category) = (asked.size, asked.weight, asked.base, asked.category)
            switch family {
            case .generic(let g):
                let design: UIFontDescriptor.SystemDesign? = switch CssFontGeneric(rawValue: g) {
                case .systemUi?, .sansSerif?, .uiSansSerif?: .default
                case .serif?, .uiSerif?: .serif
                case .monospace?, .uiMonospace?: .monospaced
                case .uiRounded?: .rounded
                case nil: nil
                }
                guard let design else { return nil }
                if design == .default { return (system, false) }
                return system.fontDescriptor.withDesign(design).map { (UIFont(descriptor: $0, size: system.pointSize), false) }
            case .named(let name):
                let css = cssWeight(of: weight, size: size, base: base, category: category)
                // A text style's size: the family at the style's default size, scaled as the style.
                var points = system.pointSize
                var style: UIFont.TextStyle?
                if case .textStyle(let t)? = size, let s = TextStyles.style(t) {
                    style = s
                    points = UIFont.preferredFont(forTextStyle: s, compatibleWith: UITraitCollection(preferredContentSizeCategory: .large)).pointSize
                }
                // A family `@font-face` declares is that family, before an installed one of the same name (CSS
                // Fonts 4 §5.2); when none of its faces loads, the next family of the list is tried.
                let declared = Fonts.declares(name)
                let font: UIFont
                if declared {
                    guard let f = Fonts.font(family: name, request: asked.request, size: points) else { return nil }
                    font = f
                } else {
                    guard let installed = UIFont.familyNames.first(where: { $0.caseInsensitiveCompare(name) == .orderedSame }) else {
                        return nil
                    }
                    let d = UIFontDescriptor(fontAttributes: [
                        .family: installed,
                        .traits: [UIFontDescriptor.TraitKey.weight: cssWeight(Float(css)).rawValue],
                    ])
                    font = UIFont(descriptor: d, size: points)
                }
                if let style {
                    return (UIFontMetrics(forTextStyle: style).scaledFont(for: font, compatibleWith: UITraitCollection(preferredContentSizeCategory: category)), declared)
                }
                return (font, declared)
            }
        }
    }

    /// The fonts resolved last, by what they come from: the text's styles, the label's own font and
    /// the content size category (a list of alike labels resolves one font). Fonts registered or
    /// unregistered with the system empty it: a named family may resolve differently then. Used on
    /// the main thread only, as the painter is.
    enum FontCache {
        private struct SimpleFontKey: Hashable {
            let sizeKind: UInt8
            let sizeVal: UInt32
            let weightKind: UInt8
            let weightVal: UInt32
            let italic: Bool
            let base: UIFont
            let category: UIContentSizeCategory
        }

        private struct Entry {
            let spec: TextSpec
            let base: UIFont
            let category: UIContentSizeCategory
            let font: UIFont
        }

        nonisolated(unsafe) private static var simple: [SimpleFontKey: UIFont] = [:]
        nonisolated(unsafe) private static var entries: [Entry] = []
        nonisolated(unsafe) private static var observing = false
        private static let simpleLimit = 128
        private static let limit = 32

        private static func simpleKey(_ spec: TextSpec, base: UIFont, category: UIContentSizeCategory) -> SimpleFontKey? {
            guard spec.families.isEmpty, spec.featureSettings.isEmpty, spec.variationSettings.isEmpty,
                  spec.variantNumeric == 0, spec.variantCaps == 0, spec.variantLigatures == 0, spec.variantPosition == 0,
                  spec.fontWidth == 100, spec.opticalSizing == 0
            else { return nil }
            let sizeKind: UInt8
            let sizeVal: UInt32
            switch spec.fontSize {
            case nil:
                sizeKind = 0; sizeVal = 0
            case .number(let n)?:
                sizeKind = 1; sizeVal = n.bitPattern
            case .textStyle(let c)?:
                sizeKind = 2; sizeVal = UInt32(c)
            default:
                return nil
            }
            let weightKind: UInt8
            let weightVal: UInt32
            switch spec.fontWeight {
            case nil:
                weightKind = 0; weightVal = 0
            case .number(let n)?:
                weightKind = 1; weightVal = n.bitPattern
            case .textStyle(let c)?:
                weightKind = 2; weightVal = UInt32(c)
            default:
                return nil
            }
            return SimpleFontKey(
                sizeKind: sizeKind, sizeVal: sizeVal,
                weightKind: weightKind, weightVal: weightVal,
                italic: spec.italic, base: base, category: category)
        }

        static func font(_ spec: TextSpec, base: UIFont, category: UIContentSizeCategory) -> UIFont? {
            if let key = simpleKey(spec, base: base, category: category) {
                return simple[key]
            }
            guard let i = entries.firstIndex(where: {
                $0.category == category && ($0.base === base || $0.base.isEqual(base)) && $0.spec == spec
            }) else { return nil }
            let e = entries[i]
            if i > 0 {
                entries.remove(at: i)
                entries.insert(e, at: 0)
            }
            return e.font
        }

        /// Forgets every font: the faces of `@font-face` changed (`Fonts`).
        static func clear() {
            simple.removeAll()
            entries.removeAll()
        }

        static func add(_ spec: TextSpec, base: UIFont, category: UIContentSizeCategory, font: UIFont) {
            observe()
            if let key = simpleKey(spec, base: base, category: category) {
                if simple.count >= simpleLimit { simple.removeAll(keepingCapacity: true) }
                simple[key] = font
                return
            }
            entries.insert(Entry(spec: spec, base: base, category: category, font: font), at: 0)
            if entries.count > limit { entries.removeLast() }
        }

        private static func observe() {
            guard !observing else { return }
            observing = true
            CFNotificationCenterAddObserver(
                CFNotificationCenterGetLocalCenter(), nil,
                { _, _, _, _, _ in
                    // Core Text may post it on any thread.
                    if Thread.isMainThread {
                        FontCache.clear()
                    } else {
                        DispatchQueue.main.async { FontCache.clear() }
                    }
                },
                kCTFontManagerRegisteredFontsChangedNotification, nil, .deliverImmediately)
        }
    }

    /// The font a text's variants and settings ask for (CSS Fonts 4 §7): OpenType features in the
    /// font descriptor — the variants' first, then `font-feature-settings`, a later tag replacing
    /// an earlier one —, variation axes, the width, the optical size. A feature or an axis the font
    /// hasn't changes nothing, as in a browser.
    enum FontFeatures {
        static let wdth = 0x7764_7468

        /// `font-variant-numeric` bits → features.
        private static let numeric: [(UInt16, String)] = [
            (1, "lnum"), (2, "onum"), (4, "pnum"), (8, "tnum"), (16, "frac"), (32, "afrc"), (64, "ordn"), (128, "zero"),
        ]

        /// The features of the variants, in order.
        static func features(_ spec: TextSpec) -> [(tag: String, value: Int)] {
            var out: [(String, Int)] = []
            for (bit, tag) in numeric where spec.variantNumeric & bit != 0 { out.append((tag, 1)) }
            switch spec.variantCaps {
            case 1: out.append(("smcp", 1))
            case 2: out += [("c2sc", 1), ("smcp", 1)]
            case 3: out.append(("pcap", 1))
            case 4: out += [("c2pc", 1), ("pcap", 1)]
            case 5: out.append(("unic", 1))
            case 6: out.append(("titl", 1))
            default: break
            }
            let l = spec.variantLigatures
            if l & 256 != 0 {
                out += [("liga", 0), ("clig", 0), ("dlig", 0), ("hlig", 0), ("calt", 0)]
            } else {
                if l & 1 != 0 { out += [("liga", 1), ("clig", 1)] }
                if l & 2 != 0 { out += [("liga", 0), ("clig", 0)] }
                if l & 4 != 0 { out.append(("dlig", 1)) }
                if l & 8 != 0 { out.append(("dlig", 0)) }
                if l & 16 != 0 { out.append(("hlig", 1)) }
                if l & 32 != 0 { out.append(("hlig", 0)) }
                if l & 64 != 0 { out.append(("calt", 1)) }
                if l & 128 != 0 { out.append(("calt", 0)) }
            }
            switch spec.variantPosition {
            case 1: out.append(("subs", 1))
            case 2: out.append(("sups", 1))
            default: break
            }
            for t in spec.featureSettings {
                guard let tag = tagString(t.tag) else { continue }
                out.append((tag, Int(t.value.rounded())))
            }
            return out
        }

        /// The axes `font-variation-settings` and `font-width` set, by Core Text's tag codes; the
        /// settings win over the width.
        static func axes(_ spec: TextSpec) -> [Int: Float] {
            var out: [Int: Float] = [:]
            if spec.fontWidth != 100 { out[wdth] = spec.fontWidth }
            for t in spec.variationSettings where t.tag.count == 4 {
                out[t.tag.reduce(0) { $0 << 8 | Int($1) }] = t.value
            }
            return out
        }

        static func tagString(_ bytes: [UInt8]) -> String? {
            guard bytes.count == 4, bytes.allSatisfy({ $0 >= 0x20 && $0 < 0x7F }) else { return nil }
            return String(decoding: bytes, as: UTF8.self)
        }

        /// `font` with the spec's variants and settings; `font` itself when it asks for none.
        static func apply(_ spec: TextSpec, to font: UIFont) -> UIFont {
            let features = features(spec)
            let axes = axes(spec)
            let noOpticalSize = spec.opticalSizing == CssFontOpticalSizing.none.rawValue
            guard !features.isEmpty || !axes.isEmpty || noOpticalSize else { return font }
            var attributes: [UIFontDescriptor.AttributeName: Any] = [:]
            let descriptor = font.fontDescriptor
            if !features.isEmpty {
                let tagKey = UIFontDescriptor.FeatureKey(rawValue: kCTFontOpenTypeFeatureTag as String)
                let valueKey = UIFontDescriptor.FeatureKey(rawValue: kCTFontOpenTypeFeatureValue as String)
                // The face's own settings first; a tag set here replaces it.
                let mine = Set(features.map(\.tag))
                var settings = ((descriptor.fontAttributes[.featureSettings] as? [[UIFontDescriptor.FeatureKey: Any]]) ?? [])
                    .filter { ($0[tagKey] as? String).map { !mine.contains($0) } ?? true }
                var last: [String: Int] = [:]
                for f in features { last[f.tag] = f.value }
                var seen = Set<String>()
                for f in features where seen.insert(f.tag).inserted {
                    settings.append([tagKey: f.tag, valueKey: last[f.tag]!])
                }
                attributes[.featureSettings] = settings
            }
            let variationKey = UIFontDescriptor.AttributeName(rawValue: kCTFontVariationAttribute as String)
            if !axes.isEmpty {
                var merged = (descriptor.fontAttributes[variationKey] as? [Int: Any]) ?? [:]
                for (k, v) in axes { merged[k] = v }
                attributes[variationKey] = merged
            }
            if noOpticalSize {
                // The optical-size axis at its default instead of following the size (`none`).
                attributes[UIFontDescriptor.AttributeName(rawValue: kCTFontOpticalSizeAttribute as String)] = "none"
            }
            return UIFont(descriptor: descriptor.addingAttributes(attributes), size: font.pointSize)
        }
    }

    /// `text-align` → UIKit, for the element's CSS writing direction (`rtl`).
    static func textAlignment(_ v: StyleValue?, rtl: Bool) -> NSTextAlignment? {
        guard case .keyword(let k)? = v else { return nil }
        switch CssTextAlign(rawValue: k) {
        case .start?: return rtl ? .right : .left
        case .end?: return rtl ? .left : .right
        case .left?: return .left
        case .right?: return .right
        case .center?: return .center
        case .justify?: return .justified
        case nil: return nil
        }
    }

    /// What NitroUI set on the label, which the CSS styles are laid over.
    struct PlatformText {
        var attributed: NSAttributedString?
        var font: UIFont?
        var textColor: UIColor?
        var textAlignment: NSTextAlignment
        var semanticContentAttribute: UISemanticContentAttribute
        var numberOfLines: Int
        var lineBreakMode: NSLineBreakMode

        @MainActor init(_ label: UILabel) {
            attributed = label.attributedText
            font = label.font
            textColor = label.textColor
            textAlignment = label.textAlignment
            semanticContentAttribute = label.semanticContentAttribute
            numberOfLines = label.numberOfLines
            lineBreakMode = label.lineBreakMode
        }

        /// The attributes of its first character (NitroUI gives its whole text one set).
        var attributes: [NSAttributedString.Key: Any] {
            if let a = attributed, a.length > 0 { return a.attributes(at: 0, effectiveRange: nil) }
            var out: [NSAttributedString.Key: Any] = [:]
            if let font { out[.font] = font }
            if let textColor { out[.foregroundColor] = textColor }
            return out
        }
    }

    /// The CSS text styles of a label and the platform text they are laid over.
    @MainActor
    final class LabelText {
        /// Marks the attributed text this package set: NitroUI's has none.
        static let marker = NSAttributedString.Key("NitroCssStyledText")

        var spec = TextSpec()
        var color: StyleValue?
        var align: StyleValue?
        /// The CSS sets or set `text-align` (a host that applies its own alignment on layout,
        /// NitroUI's label, is told it: `CssPaint.textAlign`).
        private(set) var alignTouched = false
        /// CSS `direction` (`nil` is LTR / unset).
        var direction: CssDirection?
        private(set) var directionTouched = false
        /// Whether `PaintBridge.syncTextAlign` set the host's `textAlign` solely to follow CSS `direction`.
        var syncedAlignForDirection = false
        /// `line-clamp`: `nil` is the label's own number of lines, 0 no limit.
        var lineClamp: Int?
        /// `text-wrap-mode: nowrap` (`white-space: nowrap`): one line, never wrapped.
        var nowrap = false
        /// `text-overflow: ellipsis`: a line cut by the box ends in an ellipsis (when the box clips: `clipsInline`).
        var ellipsis = false
        /// The text's styled runs (nested texts), laid over ranges of its string (`TextRuns.swift`).
        private(set) var runs: TextRuns?
        /// The pieces of the shown string with where they come from in the source string, when it was made from
        /// runs (`TextRuns.attributed`).
        private var shownPieces: [RunText.ShownPiece] = []

        /// The character of the source string (the string the label's class gave it) that the character `shown`
        /// of the shown string comes from.
        func sourceOffset(shown: Int) -> Int {
            guard let piece = shownPieces.first(where: { $0.shown <= shown && shown < $0.shownEnd }) else { return shown }
            return min(piece.source + (shown - piece.shown), max(piece.sourceEnd - 1, piece.source))
        }
        /// The label's `overflow` clips its inline axis: CSS applies `text-overflow` only then. Set by its paint.
        var clipsInline = false
        /// Bitmask of the text styles the CSS sets (not `null`), mapped 1:1 via `declaredBit(for:)`.
        private(set) var declaredMask: UInt64 = 0
        private var platform: PlatformText?
        /// The text last set was empty (an empty attributed string keeps no marker).
        private var shownEmpty = false

        /// A color the text is drawn in instead of its own, while a transition of `color` shows
        /// the color in a layer over the label (`TextColor`): clear, or white and black for the
        /// mask. `nil`: its own color.
        var inkOverride: UIColor?

        /// A color the decoration lines are drawn in instead of their own, while a transition or
        /// key frames of `text-decoration-color` show it in a layer over the label: clear, or
        /// white and black for the mask. `nil`: their own color.
        var decorationOverride: UIColor?

        /// The color the styles give the decoration lines: `text-decoration-color`, else the
        /// text's (`currentcolor`).
        func decorationInk(_ label: UILabel) -> UIColor? {
            spec.decorationColor.flatMap(ColorRoles.color) ?? inkColor(label)
        }

        /// Whether the text has a decoration line this painter draws.
        var hasDecoration: Bool { spec.decorationLine & 3 != 0 }

        /// The color the styles give the text: the CSS `color`, else the platform text's.
        func inkColor(_ label: UILabel) -> UIColor? {
            if let c = color.flatMap(ColorRoles.color) { return c }
            if platform == nil || !showsOwn(label) { return label.textColor }
            return (platform?.attributes[.foregroundColor] as? UIColor) ?? platform?.textColor
        }

        static let styles: Set<UInt16> = TextSpec.styles.union([
            SID.color, SID.textAlign, SID.lineClamp, SID.textWrapMode, SID.textOverflow, SID.runs, SID.direction,
        ])

        /// 1:1 mapping from each text style ID in `styles` to a unique bit in `declaredMask` (0 for others).
        static func declaredBit(for style: UInt16) -> UInt64 {
            switch style {
            case SID.color: return 1 << 0
            case SID.fontSize: return 1 << 1
            case SID.fontWeight: return 1 << 2
            case SID.textAlign: return 1 << 3
            case SID.lineClamp: return 1 << 4
            case SID.lineHeight: return 1 << 5
            case SID.letterSpacing: return 1 << 6
            case SID.fontStyle: return 1 << 7
            case SID.fontFamily: return 1 << 8
            case SID.textDecorationLine: return 1 << 9
            case SID.textDecorationColor: return 1 << 10
            case SID.textDecorationStyle: return 1 << 11
            case SID.wordBreak: return 1 << 12
            case SID.hyphens: return 1 << 13
            case SID.textTransform: return 1 << 14
            case SID.textWrapMode: return 1 << 15
            case SID.textOverflow: return 1 << 16
            case SID.textIndent: return 1 << 17
            case SID.textUnderlineOffset: return 1 << 18
            case SID.textDecorationThickness: return 1 << 19
            case SID.fontVariantNumeric: return 1 << 20
            case SID.fontVariantCaps: return 1 << 21
            case SID.fontVariantLigatures: return 1 << 22
            case SID.fontVariantPosition: return 1 << 23
            case SID.fontFeatureSettings: return 1 << 24
            case SID.fontVariationSettings: return 1 << 25
            case SID.fontWidth: return 1 << 26
            case SID.fontOpticalSizing: return 1 << 27
            case SID.fontKerning: return 1 << 28
            case SID.runs: return 1 << 29
            case SID.direction: return 1 << 30
            default: return 0
            }
        }

        /// Fast membership check for text style IDs without hashing into `styles`.
        static func handles(_ style: UInt16) -> Bool {
            declaredBit(for: style) != 0
        }

        func hasDeclared(_ style: UInt16) -> Bool {
            (declaredMask & Self.declaredBit(for: style)) != 0
        }

        /// Fast check for whether changing `style` affects text layout metrics.
        static func affectsMetrics(_ style: UInt16) -> Bool {
            style != SID.color && style != SID.textDecorationColor && style != SID.runs && handles(style)
        }

        /// Whether any active text style depends on UIKit traits (appearance, contrast, Dynamic Type).
        var needsTraits: Bool {
            if color?.isTraitDependent == true { return true }
            if spec.fontSize?.isTraitDependent == true { return true }
            if spec.fontWeight?.isTraitDependent == true { return true }
            if spec.decorationColor?.isTraitDependent == true { return true }
            if let runs {
                for span in runs.spans {
                    for r in span.styles where r.value.isTraitDependent { return true }
                }
            }
            return false
        }

        /// The styles whose change re-measures the text (all but its colors).
        static let metrics: Set<UInt16> = styles.subtracting([SID.color, SID.textDecorationColor, SID.runs])

        var isEmpty: Bool { declaredMask == 0 }

        /// Stores a text style; `false` if `style` is not one.
        func set(_ style: UInt16, _ value: StyleValue) -> Bool {
            let bit = Self.declaredBit(for: style)
            guard bit != 0 else { return false }
            let v: StyleValue? = value == .null ? nil : value
            switch style {
            case SID.color: color = v
            case SID.textAlign:
                align = v
                alignTouched = true
            case SID.direction:
                if case .keyword(let k)? = v { direction = CssDirection(rawValue: k) } else { direction = nil }
                directionTouched = true
            case SID.lineClamp:
                if case .int(let n)? = v { lineClamp = max(Int(n), 0) } else { lineClamp = nil }
            // `wrap` and `clip` come as `null`.
            case SID.textWrapMode:
                nowrap = v != nil
            case SID.textOverflow:
                ellipsis = v != nil
            case SID.runs:
                if case .runs(let r)? = v, !r.isEmpty { runs = r } else { runs = nil }
                if let runs { RunText.reportDropped(runs) }
                if runs == nil { declaredMask &= ~bit } else { declaredMask |= bit }
                return true
            default:
                guard spec.set(style, value) else { return false }
            }
            if v == nil { declaredMask &= ~bit } else { declaredMask |= bit }
            return true
        }

        /// Whether the label shows the text this package set last.
        private func showsOwn(_ label: UILabel) -> Bool {
            if let a = label.attributedText, a.length > 0 { return a.attribute(Self.marker, at: 0, effectiveRange: nil) != nil }
            return shownEmpty && (label.text ?? "").isEmpty
        }

        /// NitroUI set the label's text: it is the platform from now on.
        func platformChanged(_ label: UILabel) {
            guard !showsOwn(label) else { return }
            platform = PlatformText(label)
        }

        /// Lays the styles over the platform text (or puts the platform back when none is set).
        func apply(_ label: UILabel) {
            let own = showsOwn(label)
            if isEmpty && inkOverride == nil && decorationOverride == nil {
                if own, let platform { restore(label, platform) }
                platform = nil
                shownEmpty = false
                return
            }
            if platform == nil || !own { platform = PlatformText(label) }
            guard let platform else { return }
            let traits = label.traitCollection
            var a = platform.attributes
            let baseFont = (a[.font] as? UIFont) ?? platform.font ?? UIFont.systemFont(ofSize: UIFont.labelFontSize)
            let font = spec.font(base: baseFont, category: traits.preferredContentSizeCategory)
            a[.font] = font
            if let colorVal = color, let c = ColorRoles.color(colorVal) {
                // Static sRGB/P3 colors are never vibrant system colors; dynamic colors resolve through
                // traits to suppress UIKit vibrancy in vibrant contexts.
                switch colorVal {
                case .rgba, .p3:
                    a[.foregroundColor] = c
                default:
                    a[.foregroundColor] = UIColor(cgColor: c.resolvedColor(with: traits).cgColor)
                }
            }
            if let inkOverride { a[.foregroundColor] = inkOverride }
            let cssRtl = direction == .rtl
            if direction != nil {
                let wantSemantic: UISemanticContentAttribute = cssRtl ? .forceRightToLeft : .forceLeftToRight
                if label.semanticContentAttribute != wantSemantic { label.semanticContentAttribute = wantSemantic }
            } else if directionTouched, label.semanticContentAttribute != platform.semanticContentAttribute {
                label.semanticContentAttribute = platform.semanticContentAttribute
            }
            let explicitAlignment = CssPaint.textAlignment(align, rtl: cssRtl)
            let effectiveAlignment: NSTextAlignment? = if let explicitAlignment {
                explicitAlignment
            } else if direction != nil, platform.textAlignment == .natural || syncedAlignForDirection {
                cssRtl ? .right : .left
            } else if directionTouched, syncedAlignForDirection {
                .left
            } else {
                nil
            }
            let lineHeightPts = TextSpec.points(spec.lineHeight, font: font)
            let hasIndent = hasDeclared(SID.textIndent)
            let needsParagraphCopy = direction != nil || directionTouched || effectiveAlignment != nil
                || lineHeightPts != nil || hasIndent || spec.hyphens != nil
                || spec.wordBreak != nil || nowrap || lineClamp != nil
            if needsParagraphCopy {
                let p = ((a[.paragraphStyle] as? NSParagraphStyle)?.mutableCopy() as? NSMutableParagraphStyle) ?? NSMutableParagraphStyle()
                if direction != nil {
                    p.baseWritingDirection = cssRtl ? .rightToLeft : .leftToRight
                } else if directionTouched {
                    p.baseWritingDirection = .natural
                }
                if let effectiveAlignment { p.alignment = effectiveAlignment }
                if let lh = lineHeightPts {
                    p.minimumLineHeight = max(lh, 0)
                    p.maximumLineHeight = max(lh, 0)
                    // CSS's half-leading: TextKit puts the extra space above the glyphs.
                    let shift = (lh - font.lineHeight) / 2
                    if shift != 0 { a[.baselineOffset] = shift } else { a[.baselineOffset] = nil }
                }
                if hasIndent {
                    let (firstLine, otherLines) = spec.indent.heads(first: true)
                    p.firstLineHeadIndent = firstLine
                    p.headIndent = otherLines
                }
                if let h = spec.hyphens {
                    p.hyphenationFactor = h == 2 ? 1 : 0
                    p.usesDefaultHyphenation = h == 2
                    if h == 2 { a[NSAttributedString.Key(kCTLanguageAttributeName as String)] = Locale.current.identifier(.bcp47) }
                }
                if let wb = spec.wordBreak {
                    p.lineBreakStrategy = wb == 2 ? [.standard, .hangulWordPriority] : .standard
                    if wb == 1 { p.lineBreakMode = .byCharWrapping }
                }
                if nowrap {
                    // One line: cut at the box's edge, with an ellipsis where `text-overflow` asks for one and the box clips.
                    p.lineBreakMode = ellipsis && clipsInline ? .byTruncatingTail : .byClipping
                } else if lineClamp != nil, spec.wordBreak != 1 {
                    // A clamped text ends in an ellipsis; with no limit the label's own breaking.
                    p.lineBreakMode = (lineClamp ?? 0) > 0 ? .byTruncatingTail : platform.lineBreakMode
                }
                a[.paragraphStyle] = p
            } else {
                a[.paragraphStyle] = (a[.paragraphStyle] as? NSParagraphStyle) ?? NSParagraphStyle.default
            }
            if let k = TextSpec.points(spec.letterSpacing, font: font) { a[.kern] = k }
            // `font-kerning: none`: Core Text kerns no pair under a kern of 0.
            if spec.kerning == CssFontKerning.none.rawValue, spec.letterSpacing == nil { a[.kern] = 0 }
            if spec.drawsOwnLines {
                // The painter's own lines (`Decorations.swift`): none of UIKit's.
                a[.underlineStyle] = nil
                a[.strikethroughStyle] = nil
            } else if hasDeclared(SID.textDecorationLine) || hasDeclared(SID.textDecorationStyle) {
                let style = TextSpec.underlineStyle(spec.decorationStyle)
                a[.underlineStyle] = spec.decorationLine & 1 != 0 ? style.rawValue : nil
                a[.strikethroughStyle] = spec.decorationLine & 2 != 0 ? style.rawValue : nil
            }
            if let decColorVal = spec.decorationColor, let c = ColorRoles.color(decColorVal) {
                let resolved: UIColor = switch decColorVal {
                case .rgba, .p3: c
                default: UIColor(cgColor: c.resolvedColor(with: traits).cgColor)
                }
                if spec.decorationLine & 1 != 0 { a[.underlineColor] = resolved }
                if spec.decorationLine & 2 != 0 { a[.strikethroughColor] = resolved }
            }
            if let decorationOverride {
                if spec.decorationLine & 1 != 0 { a[.underlineColor] = decorationOverride }
                if spec.decorationLine & 2 != 0 { a[.strikethroughColor] = decorationOverride }
            }
            if spec.decorationStyle == CssTextDecorationStyle.wavy.rawValue {
                CssPaint.report("text-decoration: a wavy line isn't drawn yet (solid)")
            }
            a[Self.marker] = true
            let source = platform.attributed?.string ?? ""
            let text: NSAttributedString
            if let runs, !runs.spans.isEmpty {
                text = RunText.attributed(runs, source: source, base: a, spec: spec, platformFont: baseFont, traits: traits, inkOverride: inkOverride, map: &shownPieces)
            } else {
                shownPieces = []
                text = NSAttributedString(string: spec.text(source), attributes: a)
            }
            if nowrap { label.numberOfLines = 1 } else if let lines = lineClamp { label.numberOfLines = lines } else if label.numberOfLines != platform.numberOfLines {
                label.numberOfLines = platform.numberOfLines
            }
            label.attributedText = text
            if let effectiveAlignment, label.textAlignment != effectiveAlignment { label.textAlignment = effectiveAlignment }
            shownEmpty = text.length == 0
        }

        /// Every text style is `null` again: NitroUI's text as it set it.
        private func restore(_ label: UILabel, _ p: PlatformText) {
            if let f = p.font { label.font = f }
            if let c = p.textColor { label.textColor = c }
            label.numberOfLines = p.numberOfLines
            label.lineBreakMode = p.lineBreakMode
            label.semanticContentAttribute = p.semanticContentAttribute
            label.textAlignment = p.textAlignment
            label.attributedText = p.attributed
        }
    }
}
