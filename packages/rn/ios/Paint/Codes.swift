// The catalog numbers the painting switches on: the style ids (`css_schema::StyleProp`, as `SID`
// short names) and the keyword and op codes of the values (`css_schema`'s code enums). When
// css-schema changes, these must follow (the engine and this file read the same schema).

extension CssPaint {
    /// Limits of the value format (`css_schema::Limits`).
    enum WireLimits {
        static let maxColorDepth = 8
        static let maxPathCommands = 4096
        static let maxFamilies = 8
    }

    /// Style ids (`css_schema::StyleProp` codes).
    enum SID {
        static let color: UInt16 = 38
        static let backgroundColor: UInt16 = 39
        static let opacity: UInt16 = 40
        static let objectFit: UInt16 = 112
        static let objectPosition: UInt16 = 113
        /// `border-top-width` … `border-left-width`.
        static let borderWidth: ClosedRange<UInt16> = 41...44
        /// `border-top-color` … `border-left-color`.
        static let borderColor: ClosedRange<UInt16> = 45...48
        /// `border-top-left-radius` … `border-bottom-left-radius`.
        static let borderRadius: ClosedRange<UInt16> = 49...52
        static let fontSize: UInt16 = 53
        static let fontWeight: UInt16 = 54
        static let textAlign: UInt16 = 55
        static let lineClamp: UInt16 = 56
        static let transform: UInt16 = 59
        static let lineHeight: UInt16 = 66
        static let letterSpacing: UInt16 = 67
        static let fontStyle: UInt16 = 68
        static let fontFamily: UInt16 = 69
        static let textDecorationLine: UInt16 = 70
        static let textDecorationColor: UInt16 = 71
        static let textDecorationStyle: UInt16 = 72
        static let overflowWrap: UInt16 = 73
        static let wordBreak: UInt16 = 74
        static let hyphens: UInt16 = 75
        static let boxShadow: UInt16 = 76
        static let cornerShape: UInt16 = 77
        static let textTransform: UInt16 = 78
        static let colorScheme: UInt16 = 79
        /// `overflow-x`.
        static let overflow: UInt16 = 32
        static let overflowY: UInt16 = 82
        static let visibility: UInt16 = 83
        static let backgroundImage: UInt16 = 88
        /// `border-top-style` … `border-left-style`.
        static let borderStyle: ClosedRange<UInt16> = 89...92
        static let outlineWidth: UInt16 = 93
        static let outlineStyle: UInt16 = 94
        static let outlineColor: UInt16 = 95
        static let outlineOffset: UInt16 = 96
        static let clipPath: UInt16 = 97
        static let maskImage: UInt16 = 98
        static let filter: UInt16 = 99
        static let backdropFilter: UInt16 = 100
        static let mixBlendMode: UInt16 = 101
        static let textShadow: UInt16 = 103
        static let transformOrigin: UInt16 = 104
        static let translate: UInt16 = 105
        static let rotate: UInt16 = 106
        static let scale: UInt16 = 107
        static let perspective: UInt16 = 108
        static let perspectiveOrigin: UInt16 = 109
        static let backfaceVisibility: UInt16 = 110
        static let transformStyle: UInt16 = 111
        static let textWrapMode: UInt16 = 114
        static let whiteSpaceCollapse: UInt16 = 115
        static let textWrapStyle: UInt16 = 116
        static let textOverflow: UInt16 = 117
        static let textIndent: UInt16 = 118
        static let textUnderlineOffset: UInt16 = 119
        static let textDecorationThickness: UInt16 = 120
        static let textUnderlinePosition: UInt16 = 121
        static let fontVariantNumeric: UInt16 = 122
        static let fontVariantCaps: UInt16 = 123
        static let fontVariantLigatures: UInt16 = 124
        static let fontVariantPosition: UInt16 = 125
        static let fontFeatureSettings: UInt16 = 126
        static let fontVariationSettings: UInt16 = 127
        static let fontWidth: UInt16 = 128
        static let fontOpticalSizing: UInt16 = 129
        static let fontKerning: UInt16 = 130
        static let tabSize: UInt16 = 131
        static let wordSpacing: UInt16 = 132
        static let verticalAlign: UInt16 = 133
        /// The engine's: the view's place among its siblings (`Int`, negative; `Null` is tree order).
        static let stack: UInt16 = 191
        /// The engine's: how the view takes presses (`Int` bits: 1 not itself, 2 nor its descendants).
        static let hit: UInt16 = 192
        /// The engine's: a text field's `::placeholder` styles, a `records` value.
        static let placeholder: UInt16 = 194
        /// The engine's: a text's styled runs (nested texts), a `runs` value.
        static let runs: UInt16 = 195
        /// Writing direction (`direction: ltr | rtl`).
        static let direction: UInt16 = 196
    }

    enum CssDirection: UInt16 {
        case ltr = 0, rtl = 1
    }

    enum CssLineStyle: UInt16 {
        case solid = 0, dashed, dotted, double, groove, ridge, inset, outset, none, hidden, auto
    }

    enum CssOverflow: UInt16 {
        case visible = 0, hidden, clip, scroll
    }

    enum CssObjectFit: UInt16 {
        case fill = 0, contain, cover, unscaled, scaleDown
    }

    enum CssTextAlign: UInt16 {
        case start = 0, end, left, right, center, justify
    }

    enum CssColorScheme: UInt16 {
        case light = 0, dark, follow
    }

    enum CssFontGeneric: UInt8 {
        case systemUi = 0, sansSerif, serif, monospace, uiRounded, uiSerif, uiSansSerif, uiMonospace
    }

    enum CssFontKerning: UInt16 {
        case auto = 0, normal, none
    }

    enum CssFontOpticalSizing: UInt16 {
        case auto = 0, none
    }

    enum CssTextDecorationStyle: UInt16 {
        case solid = 0, double, dotted, dashed, wavy
    }

    enum CssBlendMode: UInt16 {
        case normal = 0, multiply, screen, overlay, darken, lighten, colorDodge, colorBurn, hardLight, softLight,
             difference, exclusion, hue, saturation, color, luminosity, plusLighter
    }

    enum CssTransform3Op: UInt8 {
        case translate = 0, scale, rotate, skew, perspective, matrix, matrix3d
    }

    enum CssFilterOp: UInt8 {
        case blur = 0, brightness, contrast, dropShadow, grayscale, hueRotate, invert, opacity, saturate, sepia
        /// `-nuc-material()`.
        case material = 10
    }

    enum CssChannelOp: UInt8 {
        case channel = 0, number, add, sub, mul, div, min, max, clamp, abs, sign, neg, round, mod, rem, pow, sqrt,
             exp, log, sin, cos, tan, asin, acos, atan, atan2, hypot
    }

    enum CssLayerKind: UInt8 {
        case linear = 0, radial, conic, image
    }

    enum CssLayerRepeat: UInt8 {
        case `repeat` = 0, noRepeat
    }

    enum CssLayerClip: UInt8 {
        case borderBox = 0, paddingBox, contentBox, text
    }

    enum CssMaskMode: UInt8 {
        case alpha = 0, luminance
    }

    enum CssMaskComposite: UInt8 {
        case add = 0, subtract, intersect, exclude
    }

    enum CssLengthKind: UInt8 {
        case pt = 0, percent
    }
}
