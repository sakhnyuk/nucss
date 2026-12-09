// The catalog numbers the painting switches on: the style ids (`css_schema::StyleProp`, as `SID`
// short names) and the keyword and op codes of the values (`css_schema`'s code enums). When
// css-schema changes, these must follow (the engine and this file read the same schema).
//
// The Kotlin side of ios/Paint/Codes.swift. Codes are `Int` (the wire's `u8` and `u16` fit); an enum's
// `fromCode` is Swift's `init?(rawValue:)`. Platform-independent: Kotlin stdlib only.

package com.margelo.nitro.css.paint

/** Limits of the value format (`css_schema::Limits`). */
internal object WireLimits {
  const val MAX_COLOR_DEPTH = 8
  const val MAX_PATH_COMMANDS = 4096
  const val MAX_FAMILIES = 8
}

/** Style ids (`css_schema::StyleProp` codes). */
internal object SID {
  const val COLOR = 38
  const val BACKGROUND_COLOR = 39
  const val OPACITY = 40
  const val OBJECT_FIT = 112
  const val OBJECT_POSITION = 113
  /** `border-top-width` … `border-left-width`. */
  val BORDER_WIDTH: IntRange = 41..44
  /** `border-top-color` … `border-left-color`. */
  val BORDER_COLOR: IntRange = 45..48
  /** `border-top-left-radius` … `border-bottom-left-radius`. */
  val BORDER_RADIUS: IntRange = 49..52
  const val FONT_SIZE = 53
  const val FONT_WEIGHT = 54
  const val TEXT_ALIGN = 55
  const val LINE_CLAMP = 56
  const val TRANSFORM = 59
  const val LINE_HEIGHT = 66
  const val LETTER_SPACING = 67
  const val FONT_STYLE = 68
  const val FONT_FAMILY = 69
  const val TEXT_DECORATION_LINE = 70
  const val TEXT_DECORATION_COLOR = 71
  const val TEXT_DECORATION_STYLE = 72
  const val OVERFLOW_WRAP = 73
  const val WORD_BREAK = 74
  const val HYPHENS = 75
  const val BOX_SHADOW = 76
  const val CORNER_SHAPE = 77
  const val TEXT_TRANSFORM = 78
  const val COLOR_SCHEME = 79
  /** `overflow-x`. */
  const val OVERFLOW = 32
  const val OVERFLOW_Y = 82
  const val VISIBILITY = 83
  const val BACKGROUND_IMAGE = 88
  /** `border-top-style` … `border-left-style`. */
  val BORDER_STYLE: IntRange = 89..92
  const val OUTLINE_WIDTH = 93
  const val OUTLINE_STYLE = 94
  const val OUTLINE_COLOR = 95
  const val OUTLINE_OFFSET = 96
  const val CLIP_PATH = 97
  const val MASK_IMAGE = 98
  const val FILTER = 99
  const val BACKDROP_FILTER = 100
  const val MIX_BLEND_MODE = 101
  const val TEXT_SHADOW = 103
  const val TRANSFORM_ORIGIN = 104
  const val TRANSLATE = 105
  const val ROTATE = 106
  const val SCALE = 107
  const val PERSPECTIVE = 108
  const val PERSPECTIVE_ORIGIN = 109
  const val BACKFACE_VISIBILITY = 110
  const val TRANSFORM_STYLE = 111
  const val TEXT_WRAP_MODE = 114
  const val WHITE_SPACE_COLLAPSE = 115
  const val TEXT_WRAP_STYLE = 116
  const val TEXT_OVERFLOW = 117
  const val TEXT_INDENT = 118
  const val TEXT_UNDERLINE_OFFSET = 119
  const val TEXT_DECORATION_THICKNESS = 120
  const val TEXT_UNDERLINE_POSITION = 121
  const val FONT_VARIANT_NUMERIC = 122
  const val FONT_VARIANT_CAPS = 123
  const val FONT_VARIANT_LIGATURES = 124
  const val FONT_VARIANT_POSITION = 125
  const val FONT_FEATURE_SETTINGS = 126
  const val FONT_VARIATION_SETTINGS = 127
  const val FONT_WIDTH = 128
  const val FONT_OPTICAL_SIZING = 129
  const val FONT_KERNING = 130
  const val TAB_SIZE = 131
  const val WORD_SPACING = 132
  const val VERTICAL_ALIGN = 133
  /** The engine's: the view's place among its siblings (`Int`, negative; `Null` is tree order). */
  const val STACK = 191
  /** The engine's: how the view takes presses (`Int` bits: 1 not itself, 2 nor its descendants). */
  const val HIT = 192
  /** The engine's: a text field's `::placeholder` styles, a `Records` value. */
  const val PLACEHOLDER = 194
  /** The engine's: a text's styled runs (nested texts), a `Runs` value. */
  const val RUNS = 195
  /** Writing direction (`direction: ltr | rtl`). */
  const val DIRECTION = 196

  /** Highest style id handled by this package (bounds for lookup tables). */
  const val MAX_SID = DIRECTION
}

/** `u16` codes. */
internal enum class CssDirection(val code: Int) {
  LTR(0), RTL(1);

  companion object {
    fun fromCode(code: Int): CssDirection? = entries.firstOrNull { it.code == code }
  }
}

/** `u16` codes. */
internal enum class CssLineStyle(val code: Int) {
  SOLID(0), DASHED(1), DOTTED(2), DOUBLE(3), GROOVE(4), RIDGE(5), INSET(6), OUTSET(7), NONE(8), HIDDEN(9), AUTO(10);

  companion object {
    fun fromCode(code: Int): CssLineStyle? = entries.firstOrNull { it.code == code }
  }
}

/** `u16` codes. */
internal enum class CssOverflow(val code: Int) {
  VISIBLE(0), HIDDEN(1), CLIP(2), SCROLL(3);

  companion object {
    fun fromCode(code: Int): CssOverflow? = entries.firstOrNull { it.code == code }
  }
}

/** `u16` codes. */
internal enum class CssObjectFit(val code: Int) {
  FILL(0), CONTAIN(1), COVER(2), UNSCALED(3), SCALE_DOWN(4);

  companion object {
    fun fromCode(code: Int): CssObjectFit? = entries.firstOrNull { it.code == code }
  }
}

/** `u16` codes. */
internal enum class CssTextAlign(val code: Int) {
  START(0), END(1), LEFT(2), RIGHT(3), CENTER(4), JUSTIFY(5);

  companion object {
    fun fromCode(code: Int): CssTextAlign? = entries.firstOrNull { it.code == code }
  }
}

/** `u16` codes. */
internal enum class CssColorScheme(val code: Int) {
  LIGHT(0), DARK(1), FOLLOW(2);

  companion object {
    fun fromCode(code: Int): CssColorScheme? = entries.firstOrNull { it.code == code }
  }
}

/** `u8` codes. */
internal enum class CssFontGeneric(val code: Int) {
  SYSTEM_UI(0), SANS_SERIF(1), SERIF(2), MONOSPACE(3), UI_ROUNDED(4), UI_SERIF(5), UI_SANS_SERIF(6), UI_MONOSPACE(7);

  companion object {
    fun fromCode(code: Int): CssFontGeneric? = entries.firstOrNull { it.code == code }
  }
}

/** `u16` codes. */
internal enum class CssFontKerning(val code: Int) {
  AUTO(0), NORMAL(1), NONE(2);

  companion object {
    fun fromCode(code: Int): CssFontKerning? = entries.firstOrNull { it.code == code }
  }
}

/** `u16` codes. */
internal enum class CssFontOpticalSizing(val code: Int) {
  AUTO(0), NONE(1);

  companion object {
    fun fromCode(code: Int): CssFontOpticalSizing? = entries.firstOrNull { it.code == code }
  }
}

/** `u16` codes. */
internal enum class CssTextDecorationStyle(val code: Int) {
  SOLID(0), DOUBLE(1), DOTTED(2), DASHED(3), WAVY(4);

  companion object {
    fun fromCode(code: Int): CssTextDecorationStyle? = entries.firstOrNull { it.code == code }
  }
}

/** `u16` codes. */
internal enum class CssBlendMode(val code: Int) {
  NORMAL(0), MULTIPLY(1), SCREEN(2), OVERLAY(3), DARKEN(4), LIGHTEN(5), COLOR_DODGE(6), COLOR_BURN(7),
  HARD_LIGHT(8), SOFT_LIGHT(9), DIFFERENCE(10), EXCLUSION(11), HUE(12), SATURATION(13), COLOR(14),
  LUMINOSITY(15), PLUS_LIGHTER(16);

  companion object {
    fun fromCode(code: Int): CssBlendMode? = entries.firstOrNull { it.code == code }
  }
}

/** `u8` codes. */
internal enum class CssTransform3Op(val code: Int) {
  TRANSLATE(0), SCALE(1), ROTATE(2), SKEW(3), PERSPECTIVE(4), MATRIX(5), MATRIX3D(6);

  companion object {
    fun fromCode(code: Int): CssTransform3Op? = entries.firstOrNull { it.code == code }
  }
}

/** `u8` codes. */
internal enum class CssFilterOp(val code: Int) {
  BLUR(0), BRIGHTNESS(1), CONTRAST(2), DROP_SHADOW(3), GRAYSCALE(4), HUE_ROTATE(5), INVERT(6), OPACITY(7),
  SATURATE(8), SEPIA(9),
  /** `-nuc-material()`. */
  MATERIAL(10);

  companion object {
    fun fromCode(code: Int): CssFilterOp? = entries.firstOrNull { it.code == code }
  }
}

/** `u8` codes. */
internal enum class CssChannelOp(val code: Int) {
  CHANNEL(0), NUMBER(1), ADD(2), SUB(3), MUL(4), DIV(5), MIN(6), MAX(7), CLAMP(8), ABS(9), SIGN(10), NEG(11),
  ROUND(12), MOD(13), REM(14), POW(15), SQRT(16), EXP(17), LOG(18), SIN(19), COS(20), TAN(21), ASIN(22),
  ACOS(23), ATAN(24), ATAN2(25), HYPOT(26);

  companion object {
    fun fromCode(code: Int): CssChannelOp? = entries.firstOrNull { it.code == code }
  }
}

/** `u8` codes. */
internal enum class CssLayerKind(val code: Int) {
  LINEAR(0), RADIAL(1), CONIC(2), IMAGE(3);

  companion object {
    fun fromCode(code: Int): CssLayerKind? = entries.firstOrNull { it.code == code }
  }
}

/** `u8` codes. */
internal enum class CssLayerRepeat(val code: Int) {
  REPEAT(0), NO_REPEAT(1);

  companion object {
    fun fromCode(code: Int): CssLayerRepeat? = entries.firstOrNull { it.code == code }
  }
}

/** `u8` codes. */
internal enum class CssLayerClip(val code: Int) {
  BORDER_BOX(0), PADDING_BOX(1), CONTENT_BOX(2), TEXT(3);

  companion object {
    fun fromCode(code: Int): CssLayerClip? = entries.firstOrNull { it.code == code }
  }
}

/** `u8` codes. */
internal enum class CssMaskMode(val code: Int) {
  ALPHA(0), LUMINANCE(1);

  companion object {
    fun fromCode(code: Int): CssMaskMode? = entries.firstOrNull { it.code == code }
  }
}

/** `u8` codes. */
internal enum class CssMaskComposite(val code: Int) {
  ADD(0), SUBTRACT(1), INTERSECT(2), EXCLUDE(3);

  companion object {
    fun fromCode(code: Int): CssMaskComposite? = entries.firstOrNull { it.code == code }
  }
}

/** `u8` codes. */
internal enum class CssLengthKind(val code: Int) {
  PT(0), PERCENT(1);

  companion object {
    fun fromCode(code: Int): CssLengthKind? = entries.firstOrNull { it.code == code }
  }
}
