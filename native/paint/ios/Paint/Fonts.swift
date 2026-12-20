// The faces of the stylesheet's `@font-face` rules on UIKit: the registry the bundler plugin's modules fill
// (`CssFonts`, src/fonts.ts), the font files, and the `UIFont` of a family for what a text asks for. Which face is
// taken is `FontMatcher`'s (FontMatch.swift).
//
// - A font file is an asset NitroUI's bundler packaged for an imported `.ttf` / `.otf`: a data set of the app's
//   asset catalog, named by the module NitroUI made of the import (`NSDataAsset`). Under the dev server nothing is
//   packaged: the plugin's own module hands the bytes over (`registerData`).
// - `local()` is an installed font by its full or PostScript name (`UIFont(name:)`).
// - A face that covers a range of weights or widths is a variable font: its `wght` / `wdth` axis is set to what
//   the text asks for, within the range. The face's own `font-feature-settings` and `font-variation-settings` are
//   set on the font; the element's go over them (`FontFeatures.apply`).
// - An upright face asked for italic is slanted by the font's matrix (14deg, as browsers do). A face lighter than
//   bold asked for bold is NOT emboldened: UIKit has no synthetic bold (Android's typeface does it).

internal import CoreText
internal import UIKit

extension CssPaint {
    enum Fonts {
        // Used on the main thread only, as the painter is.
        nonisolated(unsafe) private static var table = FontFaceTable()
        /// The font files the dev server sent, by name.
        nonisolated(unsafe) private static var files: [String: Data] = [:]
        /// The descriptors of the sources tried, `nil` for one that didn't load (asked once).
        nonisolated(unsafe) private static var descriptors: [FontFace.Source: CTFontDescriptor?] = [:]

        /// The slant of a synthesized italic: 14deg, the angle `oblique` alone means and browsers slant by.
        static let syntheticSlant = CGAffineTransform(a: 1, b: 0, c: CGFloat(tan(14.0 * Double.pi / 180)), d: 1, tx: 0, ty: 0)

        /// `CssFonts.setFaces`: the faces a `.css` file declares, in place of the ones it declared before.
        @MainActor
        static func setFaces(file: String, json: String) {
            if table.set(file: file, faces: FontFace.parse(json: json)) { changed() }
        }

        /// `CssFonts.registerData`: a font file's bytes under the name its faces know it by. `false` when the
        /// bytes are no font.
        @MainActor
        static func registerData(name: String, bytes: Data) -> Bool {
            guard CTFontManagerCreateFontDescriptorFromData(bytes as CFData) != nil else { return false }
            files[name] = bytes
            descriptors[.asset(name)] = nil
            changed()
            return true
        }

        /// An imported font prop on a rich label, without CSS face matching or synthesis.
        static func assetFont(name: String, size: CGFloat) -> UIFont? {
            let source = FontFace.Source.asset(name)
            if descriptors[source] == nil { descriptors[source] = load(source) }
            guard let descriptor = descriptors[source] ?? nil else { return nil }
            return CTFontCreateWithFontDescriptor(descriptor, size, nil) as UIFont
        }

        /// Texts styled before a face was there get their fonts again; nothing when no painted text is laid out.
        @MainActor
        private static func changed() {
            FontCache.clear()
            CssPaint.Host.onFontsChanged?()
        }

        /// Whether `@font-face` declares the family: it then stands for the name, before an installed family.
        static func declares(_ family: String) -> Bool {
            !table.faces(of: family).isEmpty
        }

        /// The font of the family's face for `request` at `size` pt; `nil` for a family no `@font-face` declares,
        /// or one none of whose faces loads. A face whose sources don't load is no face: the next best is tried.
        static func font(family: String, request: FontRequest, size: CGFloat) -> UIFont? {
            var faces = table.faces(of: family)
            while let choice = FontMatcher.pick(faces, request) {
                let face = faces[choice.index]
                if let descriptor = descriptor(of: face) {
                    return UIFont(descriptor: styled(descriptor, face: face, choice: choice), size: size)
                }
                faces.remove(at: choice.index)
            }
            return nil
        }

        /// The descriptor of a family's face for `request`, for a cascade list (the fonts a text falls back to
        /// for characters its first family lacks).
        static func descriptor(family: String, request: FontRequest) -> UIFontDescriptor? {
            var faces = table.faces(of: family)
            while let choice = FontMatcher.pick(faces, request) {
                let face = faces[choice.index]
                if let descriptor = descriptor(of: face) { return styled(descriptor, face: face, choice: choice) }
                faces.remove(at: choice.index)
            }
            return nil
        }

        /// The first of the face's sources that loads.
        private static func descriptor(of face: FontFace) -> CTFontDescriptor? {
            for source in face.sources {
                if let known = descriptors[source] {
                    if let known { return known }
                    continue
                }
                let loaded = load(source)
                descriptors[source] = .some(loaded)
                if loaded == nil {
                    CssPaint.report("@font-face: \(source) of \"\(face.family)\" is no font this app can load")
                }
                if let loaded { return loaded }
            }
            return nil
        }

        private static func load(_ source: FontFace.Source) -> CTFontDescriptor? {
            switch source {
            case .asset(let name):
                guard let data = files[name] ?? NSDataAsset(name: name)?.data else { return nil }
                return (CTFontManagerCreateFontDescriptorsFromData(data as CFData) as? [CTFontDescriptor])?.first
            case .local(let name):
                return UIFont(name: name, size: 12).map { $0.fontDescriptor as CTFontDescriptor }
            }
        }

        private static func code(_ tag: String) -> Int? {
            let bytes = Array(tag.utf8)
            return bytes.count == 4 ? bytes.reduce(0) { $0 << 8 | Int($1) } : nil
        }

        /// The face's descriptor as the text uses it: the axes of a variable face, the face's own settings, a
        /// synthesized slant.
        private static func styled(_ descriptor: CTFontDescriptor, face: FontFace, choice: FontChoice) -> UIFontDescriptor {
            var attributes: [UIFontDescriptor.AttributeName: Any] = [:]
            var axes: [Int: Any] = [:]
            if let weight = choice.weightAxis { axes[0x7767_6874] = weight }
            if let width = choice.widthAxis { axes[FontFeatures.wdth] = width }
            // The face's `font-variation-settings` go over what its weight and width gave (CSS Fonts 4 §7.2).
            for v in face.variations { if let tag = code(v.tag) { axes[tag] = v.value } }
            if !axes.isEmpty {
                attributes[UIFontDescriptor.AttributeName(rawValue: kCTFontVariationAttribute as String)] = axes
            }
            if !face.features.isEmpty {
                let tagKey = UIFontDescriptor.FeatureKey(rawValue: kCTFontOpenTypeFeatureTag as String)
                let valueKey = UIFontDescriptor.FeatureKey(rawValue: kCTFontOpenTypeFeatureValue as String)
                attributes[.featureSettings] = face.features.map { [tagKey: $0.tag, valueKey: Int($0.value.rounded())] as [UIFontDescriptor.FeatureKey: Any] }
            }
            var out = (descriptor as UIFontDescriptor)
            if !attributes.isEmpty { out = out.addingAttributes(attributes) }
            if choice.syntheticItalic { out = out.withMatrix(syntheticSlant) }
            return out
        }
    }
}
