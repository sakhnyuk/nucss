// The style values as the engine writes them (`css_paint::wire::write_style_value`) and the
// reader of a batch of `[style id][value]` records.
//
// - Untyped `throws` with one error type (`ReadError`): typed throws and `String(validating:)`
//   need a newer OS than iOS 16.
// - The engine sends a view's style changes on their own (`CssPaint.readRecords`): no header,
//   no record lengths.
// - The catalog codes it needs are in `Codes.swift`.

internal import Foundation

extension CssPaint {
    /// Why a batch stopped being read.
    enum ReadError: Error, Equatable {
        /// A value runs past the end of the batch.
        case truncated
        case invalidUtf8
        case invalidBool
        /// A tag (or a code inside a value) this reader doesn't know: a batch has no record
        /// lengths, so the batch stops there.
        case unknownTag(UInt8)
    }

    /// A bounds-checked little-endian cursor over borrowed bytes. Nothing is aligned.
    struct ByteCursor {
        private let base: UnsafeRawBufferPointer
        private(set) var pos: Int
        private let end: Int

        init(_ base: UnsafeRawBufferPointer) {
            self.base = base
            self.pos = 0
            self.end = base.count
        }

        var remaining: Int { end - pos }

        private mutating func load<T: FixedWidthInteger>(_: T.Type) throws -> T {
            let size = MemoryLayout<T>.size
            guard remaining >= size else { throw ReadError.truncated }
            let v = base.loadUnaligned(fromByteOffset: pos, as: T.self)
            pos += size
            return T(littleEndian: v)
        }

        mutating func u8() throws -> UInt8 { try load(UInt8.self) }
        mutating func u16() throws -> UInt16 { try load(UInt16.self) }
        mutating func u32() throws -> UInt32 { try load(UInt32.self) }

        mutating func f32() throws -> Float {
            Float(bitPattern: try u32())
        }

        /// `len:u32` + UTF-8, validated.
        mutating func string() throws -> String {
            let n = try u32()
            guard UInt64(n) <= UInt64(remaining) else { throw ReadError.truncated }
            let bytes = UnsafeRawBufferPointer(rebasing: base[pos..<pos + Int(n)])
            pos += Int(n)
            guard let s = String(bytes: bytes, encoding: .utf8) else { throw ReadError.invalidUtf8 }
            return s
        }

        /// `u8` 0 or 1.
        mutating func bool() throws -> Bool {
            switch try u8() {
            case 0: return false
            case 1: return true
            default: throw ReadError.invalidBool
            }
        }
    }

    /// A frame in pt (a layer's tile).
    struct Frame: Equatable {
        var x: Float
        var y: Float
        var width: Float
        var height: Float
    }

    /// A computed visual style value (`css_paint::StyleValue`).
    enum StyleValue: Equatable {
        /// Reset to the platform default.
        case null
        /// A length in pt, an opacity (0–1) or a numeric font weight.
        case number(Float)
        /// `line-clamp` (0 = no limit).
        case int(Int32)
        /// A keyword code (`text-align`).
        case keyword(UInt16)
        /// sRGB with straight alpha.
        case rgba(r: UInt8, g: UInt8, b: UInt8, a: UInt8)
        /// A color role code (`--label`, …).
        case colorRole(UInt16)
        /// A text style code (`--font-body`, …): "as that text style".
        case textStyle(UInt16)
        /// `transform` (tag 7): up to 4 functions around the view's center; none is the identity.
        case transform([TransformFunction])
        /// A color per appearance: the first entry is any / any; the color of an appearance is
        /// that of the last entry matching it.
        case colorSet([ColorSetEntry])
        /// A multiple of the view's own font size (`line-height`, `letter-spacing`).
        case em(Float)
        /// A corner's horizontal and vertical radius, in pt, when they differ.
        case pair(Float, Float)
        /// `box-shadow`: the first on top; none is "no shadow".
        case shadows([Shadow])
        /// `font-family`, in the author's order.
        case families([FontFamily])
        /// A color outside sRGB (tag 13): display-p3, gamma-encoded, 0–1, straight alpha.
        case p3(r: Float, g: Float, b: Float, a: Float)
        /// `color-mix()` the host evaluates (tag 14).
        indirect case mix(ColorMix)
        /// A relative color the host evaluates (tag 15).
        indirect case from(ColorFrom)
        /// `background-image`, `mask-image` (tag 16): the layers, the first on top.
        case layers([Layer])
        /// `transform`, `translate`, `rotate`, `scale` (tag 17): the functions in order.
        case transform3([Transform3Function])
        /// Numbers in pt (tag 18): `transform-origin`, `perspective-origin`, `text-indent`.
        case numbers([Float])
        /// `clip-path` (tag 19).
        case path(PathValue)
        /// `font-feature-settings`, `font-variation-settings` (tag 20).
        case tagValues([TagValue])
        /// Lengths a host resolves (tag 21): `object-position`.
        case lengths([LengthValue])
        /// `filter`, `backdrop-filter` (tag 22); none is `none`.
        case filters([Filter])
        /// A part's own styles (tag 23): `::placeholder` of a text field (style 194). None nested.
        case records([StyleRecord])
        /// A text's styled runs (tag 24, style 195): ranges of its string with the styles that differ there.
        case runs(TextRuns)

        /// Whether it is a color (tags 4, 5, 13, 14, 15): not a `ColorSet`.
        var isColor: Bool {
            switch self {
            case .rgba, .colorRole, .p3, .mix, .from: true
            default: false
            }
        }

        /// Whether resolving this value depends on UIKit traits (appearance, contrast, Dynamic Type).
        var isTraitDependent: Bool {
            switch self {
            case .colorRole, .colorSet, .mix, .from, .textStyle:
                return true
            case .shadows(let shadows):
                return shadows.contains { $0.color.isTraitDependent }
            case .layers(let layers):
                return layers.contains { layer in layer.stops.contains { $0.color.isTraitDependent } }
            case .filters(let filters):
                return filters.contains { f in
                    switch f {
                    case .dropShadow(_, _, _, let color): return color.isTraitDependent
                    case .material(_, let tint): return tint?.isTraitDependent == true
                    case .amount: return false
                    }
                }
            case .records(let records):
                return records.contains { $0.value.isTraitDependent }
            case .runs(let runs):
                return runs.spans.contains { span in span.styles.contains { $0.value.isTraitDependent } }
            default:
                return false
            }
        }

        /// Whether two colors are one value: the same case with the same fields, every number bit for bit. It is
        /// what the equality of their text says (`"\(a)" == "\(b)"`), without making the text. One color written in
        /// two ways (sRGB and display-p3, a set of one entry and its color, a role and its color) is two values.
        /// A value that is no color is compared by its text.
        func isSameColor(as other: StyleValue) -> Bool {
            switch (self, other) {
            case (.null, .null):
                return true
            case (.rgba, .rgba), (.colorRole, .colorRole):
                return self == other
            case let (.p3(r, g, b, a), .p3(r2, g2, b2, a2)):
                return CssPaint.same(r, r2) && CssPaint.same(g, g2) && CssPaint.same(b, b2) && CssPaint.same(a, a2)
            case let (.mix(x), .mix(y)):
                return x.space == y.space && x.hue == y.hue && CssPaint.same(x.share, y.share)
                    && CssPaint.same(x.alpha, y.alpha) && x.a.isSameColor(as: y.a) && x.b.isSameColor(as: y.b)
            case let (.from(x), .from(y)):
                return x.model == y.model && x.origin.isSameColor(as: y.origin) && x.channels.count == y.channels.count
                    && zip(x.channels, y.channels).allSatisfy { p, q in
                        p.count == q.count && zip(p, q).allSatisfy { i, j in
                            if case .number(let m) = i, case .number(let n) = j { CssPaint.same(m, n) } else { i == j }
                        }
                    }
            case let (.colorSet(x), .colorSet(y)):
                return x.count == y.count && zip(x, y).allSatisfy {
                    $0.scheme == $1.scheme && $0.contrast == $1.contrast && $0.color.isSameColor(as: $1.color)
                }
            default:
                // Two kinds of color are never one value.
                if isColorOrNone, other.isColorOrNone { return false }
                return "\(self)" == "\(other)"
            }
        }

        /// A color, a `ColorSet` or `null`: what a color style holds.
        private var isColorOrNone: Bool {
            switch self {
            case .null, .colorSet: true
            default: isColor
            }
        }
    }

    /// Float fields are compared by their bits, as their text is: −0 is not 0, and a NaN is itself.
    private static func same(_ a: Float, _ b: Float) -> Bool { a.bitPattern == b.bitPattern }

    /// `color-mix(in <space> <hue>, a, b)` after CSS's normalization of the shares: `b`'s share,
    /// 0–1, and the alpha multiplier.
    struct ColorMix: Equatable {
        var space: UInt8
        var hue: UInt8
        var share: Float
        var alpha: Float
        var a: StyleValue
        var b: StyleValue
    }

    /// A relative color: the function (`css_schema::ColorModel` code), the origin and a postfix program
    /// per channel — the three of the model, then alpha.
    struct ColorFrom: Equatable {
        var model: UInt8
        var origin: StyleValue
        var channels: [[ChannelInstruction]]
    }

    /// One instruction of a channel program (`CssChannelOp`).
    enum ChannelInstruction: Equatable {
        case channel(UInt8)
        case number(Float)
        case apply(CssChannelOp)
    }

    /// What a layer of `Layers` draws.
    enum LayerImage: Equatable {
        case linear(x1: Float, y1: Float, x2: Float, y2: Float)
        case radial(cx: Float, cy: Float, rx: Float, ry: Float)
        case conic(cx: Float, cy: Float, from: Float)
        /// An image of the stylesheet's table.
        case image(index: UInt32)
    }

    /// One stop of a gradient: its position on the gradient line and its color value.
    struct GradientStop: Equatable {
        var position: Float
        var color: StyleValue
    }

    /// One layer of `Layers`, resolved by the engine after layout. Codes stay raw.
    struct Layer: Equatable {
        var image: LayerImage
        var repeating: Bool = false
        /// The first tile in the border box, pt.
        var tile: Frame
        var spacingX: Float = 0
        var spacingY: Float = 0
        /// `CssLayerRepeat` per axis.
        var repeatX: UInt8 = 0
        var repeatY: UInt8 = 0
        /// `CssLayerClip`.
        var clip: UInt8 = 0
        /// `CssBlendMode`.
        var blend: UInt8 = 0
        /// Masks: `CssMaskMode`.
        var mode: UInt8 = 0
        /// Masks: `CssMaskComposite`.
        var composite: UInt8 = 0
        /// A gradient's interpolation (`css_schema::ColorSpace`, `css_schema::HueMethod`) and its stops.
        var space: UInt8 = 0
        var hue: UInt8 = 0
        var stops: [GradientStop] = []
    }

    /// One function of a `Transform3` value: lengths in pt, angles in degrees; `args` has the
    /// op's arity.
    struct Transform3Function: Equatable {
        let op: CssTransform3Op
        let args: [Float]

        init(_ op: CssTransform3Op, _ args: [Float]) {
            self.op = op
            self.args = args
        }

        static func arity(_ op: CssTransform3Op) -> Int {
            switch op {
            case .translate, .scale: 3
            case .rotate: 4
            case .skew: 2
            case .perspective: 1
            case .matrix: 6
            case .matrix3d: 16
            }
        }
    }

    /// One command of a `Path`, in the view's coordinates, pt.
    enum PathCommand: Equatable {
        case move(x: Float, y: Float)
        case line(x: Float, y: Float)
        case cubic(x1: Float, y1: Float, x2: Float, y2: Float, x: Float, y: Float)
        case close
    }

    /// A computed `clip-path`: `nonzero` or `evenodd`, and its commands.
    struct PathValue: Equatable {
        var evenOdd: Bool
        var commands: [PathCommand]
    }

    /// An OpenType tag (its four bytes in order) and its value.
    struct TagValue: Equatable {
        let tag: [UInt8]
        let value: Float
    }

    /// A length a host resolves: pt or a percentage.
    enum LengthValue: Equatable {
        case pt(Float)
        case percent(Float)
    }

    /// One function of a `Filters` value.
    enum Filter: Equatable {
        /// A one-number function (`blur`, `brightness`, …, `sepia`).
        case amount(CssFilterOp, Float)
        /// `color` is a color or a `ColorSet`.
        case dropShadow(x: Float, y: Float, blur: Float, color: StyleValue)
        /// `-nuc-material(<name>[, <tint>])`.
        case material(UInt8, tint: StyleValue?)
    }

    /// One shadow of a `Shadows` value; lengths in pt. `color` is a color or a `ColorSet`.
    struct Shadow: Equatable {
        var x: Float
        var y: Float
        var blur: Float
        var spread: Float
        var inset: Bool
        var color: StyleValue
    }

    /// One family of a `Families` value: a generic family (`CssFontGeneric` code) or a name.
    enum FontFamily: Equatable {
        case generic(UInt8)
        case named(String)
    }

    /// One function of a `Transform` value (tag 7): `translate(a, b)` in pt, `scale(a, b)`,
    /// `rotate(a)` in degrees.
    struct TransformFunction: Equatable {
        enum Kind: UInt8 {
            case translate = 0
            case scale = 1
            case rotate = 2
        }

        let kind: Kind
        let a: Float
        let b: Float

        init(_ kind: Kind, _ a: Float, _ b: Float = 0) {
            self.kind = kind
            self.a = a
            self.b = b
        }
    }

    /// One entry of a `ColorSet`: a color under a scheme and a contrast, each a code or `any`.
    struct ColorSetEntry: Equatable {
        static let any: UInt8 = 255
        static let light: UInt8 = 0
        static let dark: UInt8 = 1
        static let noPreference: UInt8 = 0
        static let more: UInt8 = 1
        static let less: UInt8 = 2

        let scheme: UInt8
        let contrast: UInt8
        /// A color (`isColor`): never another set.
        let color: StyleValue

        /// Whether the entry applies under an appearance (an unknown code matches nothing).
        func matches(scheme s: UInt8, contrast c: UInt8) -> Bool {
            let sm = scheme == Self.any || (scheme <= Self.dark && scheme == s)
            let cm = contrast == Self.any || (contrast <= Self.less && contrast == c)
            return sm && cm
        }

        /// The color of an appearance: the last entry matching it.
        static func pick(_ entries: [ColorSetEntry], scheme: UInt8, contrast: UInt8) -> StyleValue {
            entries.last { $0.matches(scheme: scheme, contrast: contrast) }?.color ?? .null
        }
    }

    // MARK: - Records

    /// The `runs` value (tag 24): what a text's runs (nested texts) change, by range of its source string. Laid over
    /// a label's string in `TextRuns.swift`.
    struct TextRuns: Equatable {
        /// Bit 1: the text takes touches for its runs.
        var flags: UInt8
        /// Style codes a run declares that a run doesn't take.
        var dropped: [UInt16]
        var spans: [Span]

        struct Span: Equatable {
            /// UTF-16 units of the source string (before `text-transform`).
            var start: Int
            var end: Int
            var styles: [StyleRecord]
        }

        var takesTouches: Bool { flags & 1 != 0 }
        var isEmpty: Bool { flags == 0 && spans.isEmpty && dropped.isEmpty }
    }

    /// One style change: a style id (`css_schema::StyleProp`, the `SID` numbers) and its value.
    struct StyleRecord: Equatable {
        let id: UInt16
        let value: StyleValue
    }

    /// The style id at the head of a record, as the engine writes it: a little-endian `u16`. The only place that knows the id's framing.
    static func readStyleId(_ c: inout ByteCursor) throws -> UInt16 {
        try c.u16()
    }

    /// The records of a batch `[style id][value]…`, in order. A batch that stops being readable
    /// (a value cut short, a tag this reader doesn't know) gives the records before that point and
    /// the error.
    static func readRecords(_ bytes: UnsafeRawBufferPointer) -> (records: [StyleRecord], error: ReadError?) {
        var c = ByteCursor(bytes)
        var out: [StyleRecord] = []
        while c.remaining > 0 {
            do {
                let id = try readStyleId(&c)
                out.append(StyleRecord(id: id, value: try StyleValueReader.styleValue(&c)))
            } catch let e as ReadError {
                return (out, e)
            } catch {
                return (out, .truncated)
            }
        }
        return (out, nil)
    }

    /// The reader of one style value and the readers it uses.
    enum StyleValueReader {
        static func styleValue(_ c: inout ByteCursor) throws -> StyleValue {
            let tag = try c.u8()
            switch tag {
            case 0: return .null
            case 1: return .number(try c.f32())
            case 2: return .int(Int32(bitPattern: try c.u32()))
            case 3: return .keyword(try c.u16())
            case 4: return .rgba(r: try c.u8(), g: try c.u8(), b: try c.u8(), a: try c.u8())
            case 5: return .colorRole(try c.u16())
            case 6: return .textStyle(try c.u16())
            case 7:
                // More functions than 4, or an op this reader doesn't know, is unknown; a count
                // whose functions (9 bytes each) can't fit is short.
                let count = Int(try c.u8())
                guard count * 9 <= c.remaining else { throw ReadError.truncated }
                var fns: [TransformFunction] = []
                var known = count <= 4
                for _ in 0..<count {
                    let op = try c.u8(), x = try c.f32(), y = try c.f32()
                    if let k = TransformFunction.Kind(rawValue: op), known { fns.append(TransformFunction(k, x, y)) } else { known = false }
                }
                guard known else { throw ReadError.unknownTag(tag) }
                return .transform(fns)
            case 8: return try colorSet(&c)
            case 9: return .em(try c.f32())
            case 10: return .pair(try c.f32(), try c.f32())
            case 11:
                // A shadow takes at least 20 bytes (four f32, the inset bool, a tag and a role code).
                let count = Int(try c.u8())
                guard count * 20 <= c.remaining else { throw ReadError.truncated }
                var shadows: [Shadow] = []
                shadows.reserveCapacity(count)
                for _ in 0..<count {
                    let x = try c.f32(), y = try c.f32(), blur = try c.f32(), spread = try c.f32()
                    let inset = try c.bool()
                    shadows.append(Shadow(x: x, y: y, blur: blur, spread: spread, inset: inset, color: try colorValue(&c)))
                }
                return .shadows(shadows)
            case 12:
                // A family takes at least 2 bytes. More than 8, or a kind other than generic or
                // named, is unknown.
                let count = Int(try c.u8())
                guard count * 2 <= c.remaining else { throw ReadError.truncated }
                var families: [FontFamily] = []
                for _ in 0..<count {
                    switch try c.u8() {
                    case 0: families.append(.generic(try c.u8()))
                    case 1: families.append(.named(try c.string()))
                    default: throw ReadError.unknownTag(tag)
                    }
                }
                guard count <= WireLimits.maxFamilies else { throw ReadError.unknownTag(tag) }
                return .families(families)
            case 13, 14, 15:
                return try color(after: tag, &c, depth: 1)
            case 16:
                // A layer takes at least 35 bytes: its kind, tile, spacing, six codes and an index.
                let count = try count8(&c, minItemSize: 35)
                var layers: [Layer] = []
                layers.reserveCapacity(count)
                for _ in 0..<count { layers.append(try layer(&c)) }
                return .layers(layers)
            case 17:
                // A function takes at least 5 bytes; an op this reader doesn't know is unknown.
                let count = try count8(&c, minItemSize: 5)
                var fns: [Transform3Function] = []
                fns.reserveCapacity(count)
                for _ in 0..<count {
                    guard let op = CssTransform3Op(rawValue: try c.u8()) else { throw ReadError.unknownTag(tag) }
                    var args: [Float] = []
                    for _ in 0..<Transform3Function.arity(op) { args.append(try c.f32()) }
                    fns.append(Transform3Function(op, args))
                }
                return .transform3(fns)
            case 18:
                let count = try count8(&c, minItemSize: 4)
                var values: [Float] = []
                values.reserveCapacity(count)
                for _ in 0..<count { values.append(try c.f32()) }
                return .numbers(values)
            case 19:
                // A rule other than 0 or 1, more commands than `maxPathCommands`, or a command this
                // reader doesn't know is unknown; a command takes at least a byte.
                let evenOdd: Bool
                switch try c.u8() {
                case 0: evenOdd = false
                case 1: evenOdd = true
                default: throw ReadError.unknownTag(tag)
                }
                let count = Int(try c.u16())
                guard count <= c.remaining else { throw ReadError.truncated }
                guard count <= WireLimits.maxPathCommands else { throw ReadError.unknownTag(tag) }
                var commands: [PathCommand] = []
                commands.reserveCapacity(count)
                for _ in 0..<count {
                    switch try c.u8() {
                    case 0: commands.append(.move(x: try c.f32(), y: try c.f32()))
                    case 1: commands.append(.line(x: try c.f32(), y: try c.f32()))
                    case 2:
                        commands.append(.cubic(x1: try c.f32(), y1: try c.f32(), x2: try c.f32(), y2: try c.f32(),
                                               x: try c.f32(), y: try c.f32()))
                    case 3: commands.append(.close)
                    default: throw ReadError.unknownTag(tag)
                    }
                }
                return .path(PathValue(evenOdd: evenOdd, commands: commands))
            case 20:
                let count = try count8(&c, minItemSize: 8)
                var tags: [TagValue] = []
                tags.reserveCapacity(count)
                for _ in 0..<count {
                    let t = [try c.u8(), try c.u8(), try c.u8(), try c.u8()]
                    tags.append(TagValue(tag: t, value: try c.f32()))
                }
                return .tagValues(tags)
            case 21:
                let count = try count8(&c, minItemSize: 5)
                var lengths: [LengthValue] = []
                lengths.reserveCapacity(count)
                for _ in 0..<count {
                    let kind = try c.u8(), v = try c.f32()
                    switch CssLengthKind(rawValue: kind) {
                    case .pt?: lengths.append(.pt(v))
                    case .percent?: lengths.append(.percent(v))
                    case nil: throw ReadError.unknownTag(tag)
                    }
                }
                return .lengths(lengths)
            case 22:
                // A function takes at least 3 bytes: an op and a material with no tint.
                let count = try count8(&c, minItemSize: 3)
                var filters: [Filter] = []
                filters.reserveCapacity(count)
                for _ in 0..<count { filters.append(try filter(&c)) }
                return .filters(filters)
            case 23:
                // A record takes at least 3 bytes: a style code and a tag.
                let count = try count8(&c, minItemSize: 3)
                var records: [StyleRecord] = []
                records.reserveCapacity(count)
                for _ in 0..<count {
                    let id = try c.u16()
                    let value = try styleValue(&c)
                    if case .records = value { throw ReadError.unknownTag(tag) }
                    records.append(StyleRecord(id: id, value: value))
                }
                return .records(records)
            case 24:
                let flags = try c.u8()
                let droppedCount = try count8(&c, minItemSize: 2)
                var dropped: [UInt16] = []
                dropped.reserveCapacity(droppedCount)
                for _ in 0..<droppedCount { dropped.append(try c.u16()) }
                // A span takes at least 9 bytes: its range and a count.
                let spanCount = Int(try c.u16())
                guard spanCount * 9 <= c.remaining else { throw ReadError.truncated }
                var spans: [TextRuns.Span] = []
                spans.reserveCapacity(spanCount)
                for _ in 0..<spanCount {
                    let start = try c.u32(), end = try c.u32()
                    let count = try count8(&c, minItemSize: 3)
                    var styles: [StyleRecord] = []
                    styles.reserveCapacity(count)
                    for _ in 0..<count {
                        let id = try c.u16()
                        let value = try styleValue(&c)
                        switch value {
                        case .records, .runs: throw ReadError.unknownTag(tag)
                        default: styles.append(StyleRecord(id: id, value: value))
                        }
                    }
                    spans.append(TextRuns.Span(start: Int(start), end: Int(end), styles: styles))
                }
                return .runs(TextRuns(flags: flags, dropped: dropped, spans: spans))
            default: throw ReadError.unknownTag(tag)
            }
        }

        /// A `u8` count of items of at least `minItemSize` bytes each, checked against the bytes left.
        private static func count8(_ c: inout ByteCursor, minItemSize: Int) throws -> Int {
            let count = Int(try c.u8())
            guard count * minItemSize <= c.remaining else { throw ReadError.truncated }
            return count
        }

        /// A color (tags 4, 5, 13, 14, 15) whose tag was read; `depth` 1 is the outermost.
        static func color(after tag: UInt8, _ c: inout ByteCursor, depth: Int) throws -> StyleValue {
            if tag == 14 || tag == 15, depth >= WireLimits.maxColorDepth { throw ReadError.unknownTag(tag) }
            switch tag {
            case 4: return .rgba(r: try c.u8(), g: try c.u8(), b: try c.u8(), a: try c.u8())
            case 5: return .colorRole(try c.u16())
            case 13: return .p3(r: try c.f32(), g: try c.f32(), b: try c.f32(), a: try c.f32())
            case 14:
                let space = try c.u8(), hue = try c.u8(), share = try c.f32(), alpha = try c.f32()
                let a = try color(&c, depth: depth + 1)
                let b = try color(&c, depth: depth + 1)
                return .mix(ColorMix(space: space, hue: hue, share: share, alpha: alpha, a: a, b: b))
            case 15:
                let model = try c.u8()
                let origin = try color(&c, depth: depth + 1)
                var channels: [[ChannelInstruction]] = []
                for _ in 0..<4 {
                    let len = try count8(&c, minItemSize: 1)
                    var program: [ChannelInstruction] = []
                    program.reserveCapacity(len)
                    for _ in 0..<len {
                        switch try c.u8() {
                        case 0: program.append(.channel(try c.u8()))
                        case 1: program.append(.number(try c.f32()))
                        case let code:
                            guard let op = CssChannelOp(rawValue: code) else { throw ReadError.unknownTag(tag) }
                            program.append(.apply(op))
                        }
                    }
                    channels.append(program)
                }
                return .from(ColorFrom(model: model, origin: origin, channels: channels))
            default: throw ReadError.unknownTag(tag)
            }
        }

        /// A color with its tag.
        static func color(_ c: inout ByteCursor, depth: Int) throws -> StyleValue {
            let tag = try c.u8()
            return try color(after: tag, &c, depth: depth)
        }

        /// A color or a color per appearance (tags 4, 5, 8, 13, 14, 15): of a shadow, a stop, a filter.
        static func colorValue(_ c: inout ByteCursor) throws -> StyleValue {
            let tag = try c.u8()
            return tag == 8 ? try colorSet(&c) : try color(after: tag, &c, depth: 1)
        }

        /// One layer of `Layers`: a kind this reader doesn't know is unknown.
        private static func layer(_ c: inout ByteCursor) throws -> Layer {
            let kind = try c.u8()
            let tile = Frame(x: try c.f32(), y: try c.f32(), width: try c.f32(), height: try c.f32())
            let spacingX = try c.f32(), spacingY = try c.f32()
            let repeatX = try c.u8(), repeatY = try c.u8(), clip = try c.u8(), blend = try c.u8()
            let mode = try c.u8(), composite = try c.u8()
            let image: LayerImage
            switch CssLayerKind(rawValue: kind & 0x7F) {
            case .linear?: image = .linear(x1: try c.f32(), y1: try c.f32(), x2: try c.f32(), y2: try c.f32())
            case .radial?: image = .radial(cx: try c.f32(), cy: try c.f32(), rx: try c.f32(), ry: try c.f32())
            case .conic?: image = .conic(cx: try c.f32(), cy: try c.f32(), from: try c.f32())
            case .image?: image = .image(index: try c.u32())
            case nil: throw ReadError.unknownTag(16)
            }
            var l = Layer(image: image, repeating: kind & 0x80 != 0, tile: tile, spacingX: spacingX, spacingY: spacingY,
                          repeatX: repeatX, repeatY: repeatY, clip: clip, blend: blend, mode: mode, composite: composite)
            if case .image = image { return l }
            l.space = try c.u8()
            l.hue = try c.u8()
            // A stop takes at least 7 bytes: its position, a tag and a role code.
            let count = Int(try c.u16())
            guard count * 7 <= c.remaining else { throw ReadError.truncated }
            l.stops.reserveCapacity(count)
            for _ in 0..<count {
                let position = try c.f32()
                l.stops.append(GradientStop(position: position, color: try colorValue(&c)))
            }
            return l
        }

        /// One function of `Filters`: an op this reader doesn't know is unknown (after its number).
        private static func filter(_ c: inout ByteCursor) throws -> Filter {
            let code = try c.u8()
            switch code {
            case CssFilterOp.dropShadow.rawValue:
                let x = try c.f32(), y = try c.f32(), blur = try c.f32()
                return .dropShadow(x: x, y: y, blur: blur, color: try colorValue(&c))
            case CssFilterOp.material.rawValue:
                let material = try c.u8()
                return .material(material, tint: try c.bool() ? try colorValue(&c) : nil)
            default:
                let v = try c.f32()
                guard let op = CssFilterOp(rawValue: code) else { throw ReadError.unknownTag(22) }
                return .amount(op, v)
            }
        }

        /// A `ColorSet` after its tag. An entry takes at least 5 bytes. More entries than 6, a
        /// color tag that isn't a color (another set included), or a first entry that isn't
        /// any / any is unknown.
        static func colorSet(_ c: inout ByteCursor) throws -> StyleValue {
            let tag: UInt8 = 8
            let count = Int(try c.u8())
            guard count * 5 <= c.remaining else { throw ReadError.truncated }
            var entries: [ColorSetEntry] = []
            for _ in 0..<count {
                let scheme = try c.u8(), contrast = try c.u8()
                entries.append(ColorSetEntry(scheme: scheme, contrast: contrast, color: try color(&c, depth: 1)))
            }
            guard count <= 6, let first = entries.first, first.scheme == ColorSetEntry.any, first.contrast == ColorSetEntry.any else {
                throw ReadError.unknownTag(tag)
            }
            return .colorSet(entries)
        }
    }
}
