// Font matching for `@font-face` faces (CSS Fonts 4 §5.2), without UIKit: which face of a family a text gets for
// the width, style and weight it asks for, what a variable face's axes are set to, and what is synthesized. The
// faces come from the stylesheet through `CssFonts.setFaces` (src/fonts.ts `FontFace`, as JSON). The same logic in
// Kotlin: android/.../css/paint/FontMatch.kt; both run the cases of test/vectors/font-match.txt.

internal import Foundation

extension CssPaint {
    /// One `@font-face` rule.
    struct FontFace: Equatable {
        enum Style: Equatable {
            case normal
            case italic
            /// `oblique <angle> <angle>?`, degrees, lowest first.
            case oblique(Float, Float)
        }

        /// One entry of `src`: a font file the app packaged (the asset's name), or `local()`.
        enum Source: Hashable {
            case asset(String)
            case local(String)
        }

        var family: String
        /// The weights it covers, 1–1000: one weight twice, or a variable font's range.
        var weight: ClosedRange<Float>
        var style: Style
        /// The widths it covers, percentages.
        var stretch: ClosedRange<Float>
        /// The face's own `font-feature-settings` and `font-variation-settings`: a tag and its value.
        var features: [(tag: String, value: Float)]
        var variations: [(tag: String, value: Float)]
        var sources: [Source]

        static func == (a: FontFace, b: FontFace) -> Bool {
            a.family == b.family && a.weight == b.weight && a.style == b.style && a.stretch == b.stretch
                && a.sources == b.sources
                && a.features.elementsEqual(b.features, by: { $0.tag == $1.tag && $0.value == $1.value })
                && a.variations.elementsEqual(b.variations, by: { $0.tag == $1.tag && $0.value == $1.value })
        }

        /// The faces of `CssFonts.setFaces`'s JSON; a face that can't be read is left out.
        static func parse(json: String) -> [FontFace] {
            guard let data = json.data(using: .utf8),
                  let list = try? JSONSerialization.jsonObject(with: data) as? [[String: Any]] else { return [] }
            func range(_ v: Any?, _ fallback: Float) -> ClosedRange<Float> {
                let n = (v as? [NSNumber])?.map(\.floatValue) ?? []
                let a = n.first ?? fallback
                let b = n.count > 1 ? n[1] : a
                return min(a, b)...max(a, b)
            }
            func tags(_ v: Any?) -> [(tag: String, value: Float)] {
                ((v as? [[Any]]) ?? []).compactMap { pair in
                    guard pair.count == 2, let tag = pair[0] as? String, let value = pair[1] as? NSNumber else { return nil }
                    return (tag, value.floatValue)
                }
            }
            return list.compactMap { o in
                guard let family = o["family"] as? String, !family.isEmpty else { return nil }
                let sources: [Source] = ((o["src"] as? [[String: Any]]) ?? []).compactMap { s in
                    if let asset = s["asset"] as? String { return .asset(asset) }
                    if let local = s["local"] as? String { return .local(local) }
                    return nil
                }
                guard !sources.isEmpty else { return nil }
                let style: Style
                switch o["style"] as? String {
                case "italic": style = .italic
                case "oblique":
                    let r = range(o["oblique"], 14)
                    style = .oblique(r.lowerBound, r.upperBound)
                default: style = .normal
                }
                return FontFace(family: family, weight: range(o["weight"], 400), style: style, stretch: range(o["stretch"], 100),
                                features: tags(o["features"]), variations: tags(o["variations"]), sources: sources)
            }
        }
    }

    /// What a text asks a family for.
    struct FontRequest: Equatable {
        /// 1–1000.
        var weight: Float
        var italic: Bool
        /// `font-width`, a percentage (100 is `normal`).
        var stretch: Float = 100
    }

    /// The face a request gets, with how it is used.
    struct FontChoice: Equatable {
        /// The face's index in the list matched.
        var index: Int
        /// The `wght` axis for a face that covers a range of weights (a variable font): the weight asked for,
        /// clamped to the range. `nil` for a face of one weight.
        var weightAxis: Float?
        /// The `wdth` axis, likewise.
        var widthAxis: Float?
        /// The face is lighter than bold and the text asks for bold (`font-synthesis-weight: auto`).
        var syntheticBold: Bool
        /// The face is upright and the text asks for italic (`font-synthesis-style: auto`).
        var syntheticItalic: Bool
    }

    enum FontMatcher {
        /// From this weight on a text is bold: a lighter face is emboldened (as Chrome does it).
        static let boldThreshold: Float = 600

        /// How far a face's range is from the value asked for, by the order CSS tries candidates in: the smaller
        /// the better.
        private typealias Rank = (step: Int, distance: Float)

        private static func less(_ a: Rank, _ b: Rank) -> Bool {
            a.step != b.step ? a.step < b.step : a.distance < b.distance
        }

        /// §5.2 4.a: a width inside the face's range; else, for a width of normal or narrower, narrower faces
        /// first (the nearest), then wider ones; for a wider width the other way round.
        private static func stretchRank(_ r: ClosedRange<Float>, _ wanted: Float) -> Rank {
            if r.contains(wanted) { return (0, 0) }
            let narrower: Rank? = r.upperBound < wanted ? (0, wanted - r.upperBound) : nil
            let wider: Rank? = r.lowerBound > wanted ? (0, r.lowerBound - wanted) : nil
            if wanted <= 100 {
                if let narrower { return (1, narrower.distance) }
                return (2, wider?.distance ?? 0)
            }
            if let wider { return (1, wider.distance) }
            return (2, narrower?.distance ?? 0)
        }

        /// §5.2 4.b: for italic, italic faces, then oblique ones (from 11deg up, then below it), then upright
        /// ones; for normal, upright faces, then oblique ones (from 0deg up), then italic, then backwards slants.
        private static func styleRank(_ s: FontFace.Style, italic: Bool) -> Rank {
            switch (s, italic) {
            case (.italic, true), (.normal, false): return (0, 0)
            case (.oblique(let lo, let hi), true):
                if hi >= 11 { return (1, max(lo, 11) - 11) }
                return (2, 11 - hi)
            case (.normal, true): return (3, 0)
            case (.oblique(let lo, let hi), false):
                if hi >= 0 { return (1, max(lo, 0)) }
                return (3, -hi)
            case (.italic, false): return (2, 0)
            }
        }

        /// §5.2 4.c: a weight inside the face's range; else for 400–500 heavier faces up to 500, then lighter
        /// ones, then heavier than 500; below 400 lighter faces, then heavier; above 500 heavier, then lighter.
        /// Always the nearest of its group.
        private static func weightRank(_ r: ClosedRange<Float>, _ wanted: Float) -> Rank {
            if r.contains(wanted) { return (0, 0) }
            let lighter = r.upperBound < wanted
            let distance = lighter ? wanted - r.upperBound : r.lowerBound - wanted
            if wanted >= 400 && wanted <= 500 {
                if !lighter && r.lowerBound <= 500 { return (1, distance) }
                return (lighter ? 2 : 3, distance)
            }
            if wanted < 400 { return (lighter ? 1 : 2, distance) }
            return (lighter ? 2 : 1, distance)
        }

        /// The face of `faces` (one family's, in the stylesheet's order) for `request`; `nil` for no faces. Of
        /// faces that match alike the last declared wins, as a later rule does.
        static func pick(_ faces: [FontFace], _ request: FontRequest) -> FontChoice? {
            var candidates = Array(faces.indices)
            func narrow(_ rank: (FontFace) -> Rank) {
                guard let best = candidates.map({ rank(faces[$0]) }).min(by: less) else { return }
                candidates = candidates.filter {
                    let r = rank(faces[$0])
                    return r.step == best.step && r.distance == best.distance
                }
            }
            narrow { stretchRank($0.stretch, request.stretch) }
            narrow { styleRank($0.style, italic: request.italic) }
            narrow { weightRank($0.weight, request.weight) }
            guard let index = candidates.last else { return nil }
            let face = faces[index]
            let upright = face.style == .normal
            return FontChoice(
                index: index,
                weightAxis: face.weight.lowerBound < face.weight.upperBound
                    ? min(max(request.weight, face.weight.lowerBound), face.weight.upperBound) : nil,
                widthAxis: face.stretch.lowerBound < face.stretch.upperBound
                    ? min(max(request.stretch, face.stretch.lowerBound), face.stretch.upperBound) : nil,
                syntheticBold: request.weight >= boldThreshold && face.weight.upperBound < boldThreshold,
                syntheticItalic: request.italic && upright)
        }
    }

    /// The faces registered, by the `.css` file that declares them, in the order the files first registered: a
    /// file registered again (a hot update) replaces its own faces and keeps its place, so of two alike faces the
    /// one of the later file wins, as in the stylesheet.
    struct FontFaceTable {
        private(set) var files: [(file: String, faces: [FontFace])] = []
        /// Family name, lowercased → its faces in order.
        private var families: [String: [FontFace]] = [:]

        var isEmpty: Bool { families.isEmpty }

        /// Whether anything changed.
        @discardableResult
        mutating func set(file: String, faces: [FontFace]) -> Bool {
            if let i = files.firstIndex(where: { $0.file == file }) {
                if files[i].faces == faces { return false }
                files[i].faces = faces
            } else {
                if faces.isEmpty { return false }
                files.append((file, faces))
            }
            families = [:]
            for f in files.flatMap(\.faces) { families[f.family.lowercased(), default: []].append(f) }
            return true
        }

        /// The faces of a family (names compare without case, as CSS family names do); empty for a family no
        /// `@font-face` declares.
        func faces(of family: String) -> [FontFace] {
            families[family.lowercased()] ?? []
        }
    }
}
