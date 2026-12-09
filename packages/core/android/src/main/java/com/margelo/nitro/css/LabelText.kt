package com.margelo.nitro.css

import android.content.pm.ApplicationInfo
import android.content.res.ColorStateList
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.Typeface
import android.os.Build
import android.text.Layout
import android.text.SpannableString
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.TextPaint
import android.text.TextUtils
import android.text.method.TransformationMethod
import android.text.style.CharacterStyle
import android.text.style.LeadingMarginSpan
import android.text.style.LineHeightSpan
import android.text.style.UpdateAppearance
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.widget.EditText
import android.widget.TextView
import com.margelo.nitro.css.paint.CssDirection
import com.margelo.nitro.css.paint.CssTextAlign
import com.margelo.nitro.css.paint.SID
import com.margelo.nitro.css.paint.StyleValue
import com.margelo.nitro.css.text.CssTextView
import java.util.Locale
import kotlin.math.ceil
import kotlin.math.roundToInt

/**
 * Text styles on NitroUI's label (a `TextView`), the logic of `ios/Paint/TextStyle.swift`'s
 * `LabelText`: `color`, `font-size`, `font-weight`, `font-style`, `font-family`, `line-height`,
 * `letter-spacing`, `text-align` (through the label's `textAlign` prop, `PaintBridge`),
 * `text-decoration-line`, `text-transform`, `line-clamp`, `text-indent`, `hyphens`, the font
 * variants, feature and variation settings, `font-kerning`.
 *
 * NitroUI's `HybridLabel` sets the text (a plain string, or one span for its own `lineHeight`
 * prop), the color, size and typeface from its props. The CSS styles are kept per view and laid
 * over: TextView-level properties for what has one (color, size, typeface, letter spacing, paint
 * flags, max lines, hyphenation, font features), spans over NitroUI's string for what doesn't
 * (`line-height` with CSS's half-leading, `text-indent`), and the string itself for
 * `text-transform`. What NitroUI set is the platform, put back when every style is `null` again.
 * When NitroUI sets the text again, the engine's `text_changed` hook lays the styles over the new one.
 *
 * Differences from iOS, by platform:
 * - A `px` size is dp (`COMPLEX_UNIT_DIP`): it doesn't follow the user's font scale, as on iOS. A
 *   text style keyword size (`font: body` …) is the iOS size of that style in sp (it follows it).
 * - Weights need API 28 (`Typeface.create(family, weight, italic)`); below it bold is 600 and up.
 * - `text-decoration-color` colors an underline from API 29 (the paint's underline color, in a span).
 *   SHORTCUT: a line through the text keeps the text's color (the platform has no color for it), and
 *   `text-decoration-style` other than solid isn't drawn (a TextView's lines have one style);
 *   overline and wavy neither, as on iOS.
 * - SHORTCUT: `word-break` isn't applied; reported once. `font-optical-sizing: none` isn't either.
 * - A named family is a family of the stylesheet's `@font-face` rules or a family Android has ([FontResolve]).
 */
internal class LabelText {
  companion object {
    private val specStyles =
      setOf(
        SID.FONT_SIZE, SID.FONT_WEIGHT, SID.FONT_STYLE, SID.FONT_FAMILY, SID.LINE_HEIGHT, SID.LETTER_SPACING,
        SID.TEXT_DECORATION_LINE, SID.TEXT_DECORATION_COLOR, SID.TEXT_DECORATION_STYLE, SID.WORD_BREAK, SID.HYPHENS,
        SID.TEXT_TRANSFORM, SID.TEXT_INDENT, SID.FONT_VARIANT_NUMERIC, SID.FONT_VARIANT_CAPS,
        SID.FONT_VARIANT_LIGATURES, SID.FONT_VARIANT_POSITION, SID.FONT_FEATURE_SETTINGS,
        SID.FONT_VARIATION_SETTINGS, SID.FONT_WIDTH, SID.FONT_OPTICAL_SIZING, SID.FONT_KERNING,
        SID.TEXT_DECORATION_THICKNESS, SID.TEXT_UNDERLINE_OFFSET,
      )

    /** Text styles a label receives that aren't drawn (reported once each), as on iOS. */
    private val notDrawn: Map<Int, String> =
      mapOf(
        SID.TEXT_SHADOW to "text-shadow",
        SID.WHITE_SPACE_COLLAPSE to "white-space-collapse", SID.TEXT_WRAP_STYLE to "text-wrap-style",
        SID.TEXT_UNDERLINE_POSITION to "text-underline-position", SID.TAB_SIZE to "tab-size",
        SID.WORD_SPACING to "word-spacing", SID.VERTICAL_ALIGN to "vertical-align", SID.OVERFLOW_WRAP to "overflow-wrap",
      )

    val styles: Set<Int> =
      specStyles +
        setOf(SID.COLOR, SID.TEXT_ALIGN, SID.LINE_CLAMP, SID.TEXT_WRAP_MODE, SID.TEXT_OVERFLOW, SID.RUNS, SID.DIRECTION) +
        notDrawn.keys

    private val styleMask = BooleanArray(SID.MAX_SID + 1).apply { for (id in styles) this[id] = true }

    /** O(1) unboxed membership check for text style IDs. */
    fun handles(id: Int): Boolean = id in 0..SID.MAX_SID && styleMask[id]

    /** iOS's text style sizes at the default content size (`TextStyle` codes 0…10), in sp. */
    private val textStyleSizes = floatArrayOf(34f, 28f, 22f, 20f, 17f, 15f, 17f, 16f, 13f, 12f, 11f)
    /** Their weights (headline is semibold). */
    private val textStyleWeights = intArrayOf(400, 400, 400, 400, 600, 400, 400, 400, 400, 400, 400)

    private const val BIT_COLOR_ARGB = 1 shl 0
    private const val BIT_FONT_SIZE_PT = 1 shl 1
    private const val BIT_FONT_WEIGHT_NUM = 1 shl 2
    private const val BIT_FONT_STYLE = 1 shl 3
    private const val BIT_TEXT_ALIGN = 1 shl 4
    private const val BIT_DIRECTION = 1 shl 5
    private const val BIT_LINE_CLAMP = 1 shl 6
    private const val BIT_TEXT_WRAP_MODE = 1 shl 7
    private const val BIT_TEXT_OVERFLOW = 1 shl 8
    private const val BIT_TEXT_TRANSFORM = 1 shl 9
    private const val BIT_HYPHENS = 1 shl 10
    private const val BIT_LINE_HEIGHT_PT = 1 shl 11
    private const val BIT_LETTER_SPACING_PT = 1 shl 12

    private fun argbToRgba(argb: Int): StyleValue.Rgba =
      StyleValue.Rgba((argb shr 16) and 0xFF, (argb shr 8) and 0xFF, argb and 0xFF, (argb ushr 24) and 0xFF)
  }

  /** Marks the text this package set: NitroUI's has none. */
  private object Mark

  /** Bitmask of common primitive styles stored directly in the fields below. */
  private var primMask = 0
  private var colorArgb = 0
  private var fontSizePt = 0f
  private var fontWeightNum = 0f
  private var fontStyleCode = 0
  private var lineClampVal = 0
  private var textWrapModeCode = 0
  private var textOverflowCode = 0
  private var textTransformCode = 0
  private var hyphensCode = 0
  private var lineHeightPt = 0f
  private var letterSpacingPt = 0f
  /** Non-primitive or rarer styles; `null` for plain styled text. */
  private var extra: HashMap<Int, StyleValue>? = null

  private val isEmpty: Boolean get() = primMask == 0 && (extra == null || extra!!.isEmpty())

  private fun hasBit(bit: Int): Boolean = (primMask and bit) != 0

  private fun extraOf(style: Int): StyleValue? = extra?.get(style)

  private fun hasExtra(style: Int): Boolean = extra?.containsKey(style) == true

  private fun putExtra(style: Int, value: StyleValue) {
    if (value == StyleValue.Null) {
      extra?.remove(style)
    } else {
      (extra ?: HashMap<Int, StyleValue>().also { extra = it })[style] = value
    }
  }

  /** The label's `overflow` clips its inline axis: CSS applies `text-overflow` only then. Set by its paint. */
  var clipsInline = false
  /** This set the label scrolling horizontally (one unwrapped line) and takes it back. */
  private var scrollsOneLine = false

  /** `text-align` (`CssTextAlign` code); `null`: not declared. */
  var align: Int? = null
    private set
  var alignTouched = false
    private set

  /** CSS `direction` (`CssDirection` code); `null`: LTR / unset. */
  var direction: Int? = null
    private set
  var directionTouched = false
    private set

  /** Whether `PaintBridge.syncTextAlign` set the host's `textAlign` solely to follow CSS `direction`. */
  var syncedAlignForDirection = false

  /** The label's own properties before CSS first changed them (NitroUI sets them only from its props, which CSS leaves alone). */
  private var platform: Platform? = null
  /** NitroUI's text, which the CSS text is made from; taken again whenever NitroUI sets the text. */
  private var platformText: CharSequence? = null

  /** What NitroUI set on the label, which the CSS styles are laid over. */
  private class Platform(label: TextView) {
    val colors: ColorStateList = label.textColors
    val sizePx: Float = label.textSize
    val typeface: Typeface? = label.typeface
    val letterSpacing: Float = label.letterSpacing
    val paintFlags: Int = label.paintFlags
    val maxLines: Int = label.maxLines
    val ellipsize: TextUtils.TruncateAt? = label.ellipsize
    val hyphenation: Int = label.hyphenationFrequency
    val features: String? = label.fontFeatureSettings
    val variations: String? = if (Build.VERSION.SDK_INT >= 26) label.fontVariationSettings else null
    val textDirection: Int = label.textDirection
    val gravity: Int = label.gravity
    val transformationMethod: TransformationMethod? = label.transformationMethod
  }

  /** Whether any declared text style depends on the active theme / appearance traits. */
  val needsTraits: Boolean
    get() {
      val map = extra ?: return false
      for (v in map.values) if (v.isTraitDependent) return true
      return false
    }

  /** The text's styled runs (nested texts), laid over ranges of its string ([TextRuns]). */
  private var runs: TextRuns? = null

  /** Whether the text takes touches for its runs: the engine's word, in its runs value ([TextHit]). */
  val takesTouches: Boolean get() = runs?.takesTouches == true

  /** The pieces of the shown string `(shown start, shown end, source start, source end)`, when it was made from runs. */
  private var shownPieces: List<IntArray> = emptyList()

  /** The character of the source string that the character `shown` of the shown string comes from. */
  fun sourceOffset(shown: Int): Int {
    val piece = shownPieces.firstOrNull { it[0] <= shown && shown < it[1] } ?: return shown
    return minOf(piece[2] + (shown - piece[0]), maxOf(piece[3] - 1, piece[2]))
  }

  /**
   * Zero-allocation fast path for primitive wire tags (0 Null, 1 Number, 2 IntValue, 3 Keyword, 4 Rgba).
   * Returns `true` if handled; `false` asks the caller to decode the full [StyleValue] and call [set].
   */
  fun setPrimitive(style: Int, tag: Int, floatVal: Float, intVal: Int): Boolean {
    if (style == SID.RUNS) {
      if (tag != 0) return false
      runs = null
      extra?.remove(SID.RUNS)
      return true
    }
    notDrawn[style]?.let { name ->
      if (tag != 0) CssPaint.report("$name isn't drawn yet")
      return true
    }
    when (style) {
      SID.COLOR -> when (tag) {
        0 -> {
          primMask = primMask and BIT_COLOR_ARGB.inv()
          extra?.remove(SID.COLOR)
          return true
        }
        4 -> {
          primMask = primMask or BIT_COLOR_ARGB
          colorArgb = intVal
          extra?.remove(SID.COLOR)
          return true
        }
        else -> return false
      }
      SID.FONT_SIZE -> when (tag) {
        0 -> {
          primMask = primMask and BIT_FONT_SIZE_PT.inv()
          extra?.remove(SID.FONT_SIZE)
          return true
        }
        1 -> {
          primMask = primMask or BIT_FONT_SIZE_PT
          fontSizePt = floatVal
          extra?.remove(SID.FONT_SIZE)
          return true
        }
        else -> return false
      }
      SID.FONT_WEIGHT -> when (tag) {
        0 -> {
          primMask = primMask and BIT_FONT_WEIGHT_NUM.inv()
          extra?.remove(SID.FONT_WEIGHT)
          return true
        }
        1 -> {
          primMask = primMask or BIT_FONT_WEIGHT_NUM
          fontWeightNum = floatVal
          extra?.remove(SID.FONT_WEIGHT)
          return true
        }
        else -> return false
      }
      SID.FONT_STYLE -> when (tag) {
        0 -> {
          primMask = primMask and BIT_FONT_STYLE.inv()
          fontStyleCode = 0
          extra?.remove(SID.FONT_STYLE)
          return true
        }
        3 -> {
          primMask = primMask or BIT_FONT_STYLE
          fontStyleCode = intVal
          extra?.remove(SID.FONT_STYLE)
          return true
        }
        else -> return false
      }
      SID.TEXT_ALIGN -> when (tag) {
        0 -> {
          primMask = primMask and BIT_TEXT_ALIGN.inv()
          align = null
          alignTouched = true
          extra?.remove(SID.TEXT_ALIGN)
          return true
        }
        3 -> {
          primMask = primMask or BIT_TEXT_ALIGN
          align = intVal
          alignTouched = true
          extra?.remove(SID.TEXT_ALIGN)
          return true
        }
        else -> return false
      }
      SID.DIRECTION -> when (tag) {
        0 -> {
          primMask = primMask and BIT_DIRECTION.inv()
          direction = null
          directionTouched = true
          extra?.remove(SID.DIRECTION)
          return true
        }
        3 -> {
          primMask = primMask or BIT_DIRECTION
          direction = intVal
          directionTouched = true
          extra?.remove(SID.DIRECTION)
          return true
        }
        else -> return false
      }
      SID.LINE_CLAMP -> when (tag) {
        0 -> {
          primMask = primMask and BIT_LINE_CLAMP.inv()
          lineClampVal = 0
          extra?.remove(SID.LINE_CLAMP)
          return true
        }
        2 -> {
          primMask = primMask or BIT_LINE_CLAMP
          lineClampVal = intVal
          extra?.remove(SID.LINE_CLAMP)
          return true
        }
        else -> return false
      }
      SID.TEXT_WRAP_MODE -> when (tag) {
        0 -> {
          primMask = primMask and BIT_TEXT_WRAP_MODE.inv()
          textWrapModeCode = 0
          extra?.remove(SID.TEXT_WRAP_MODE)
          return true
        }
        3 -> {
          primMask = primMask or BIT_TEXT_WRAP_MODE
          textWrapModeCode = intVal
          extra?.remove(SID.TEXT_WRAP_MODE)
          return true
        }
        else -> return false
      }
      SID.TEXT_OVERFLOW -> when (tag) {
        0 -> {
          primMask = primMask and BIT_TEXT_OVERFLOW.inv()
          textOverflowCode = 0
          extra?.remove(SID.TEXT_OVERFLOW)
          return true
        }
        3 -> {
          primMask = primMask or BIT_TEXT_OVERFLOW
          textOverflowCode = intVal
          extra?.remove(SID.TEXT_OVERFLOW)
          return true
        }
        else -> return false
      }
      SID.TEXT_TRANSFORM -> when (tag) {
        0 -> {
          primMask = primMask and BIT_TEXT_TRANSFORM.inv()
          textTransformCode = 0
          extra?.remove(SID.TEXT_TRANSFORM)
          return true
        }
        3 -> {
          primMask = primMask or BIT_TEXT_TRANSFORM
          textTransformCode = intVal
          extra?.remove(SID.TEXT_TRANSFORM)
          return true
        }
        else -> return false
      }
      SID.HYPHENS -> when (tag) {
        0 -> {
          primMask = primMask and BIT_HYPHENS.inv()
          hyphensCode = 0
          extra?.remove(SID.HYPHENS)
          return true
        }
        3 -> {
          primMask = primMask or BIT_HYPHENS
          hyphensCode = intVal
          extra?.remove(SID.HYPHENS)
          return true
        }
        else -> return false
      }
      SID.LINE_HEIGHT -> when (tag) {
        0 -> {
          primMask = primMask and BIT_LINE_HEIGHT_PT.inv()
          lineHeightPt = 0f
          extra?.remove(SID.LINE_HEIGHT)
          return true
        }
        1 -> {
          primMask = primMask or BIT_LINE_HEIGHT_PT
          lineHeightPt = floatVal
          extra?.remove(SID.LINE_HEIGHT)
          return true
        }
        else -> return false
      }
      SID.LETTER_SPACING -> when (tag) {
        0 -> {
          primMask = primMask and BIT_LETTER_SPACING_PT.inv()
          letterSpacingPt = 0f
          extra?.remove(SID.LETTER_SPACING)
          return true
        }
        1 -> {
          primMask = primMask or BIT_LETTER_SPACING_PT
          letterSpacingPt = floatVal
          extra?.remove(SID.LETTER_SPACING)
          return true
        }
        else -> return false
      }
      else -> {
        if (tag == 0) {
          extra?.remove(style)
          return true
        }
        return false
      }
    }
  }

  fun set(style: Int, value: StyleValue) {
    if (style == SID.RUNS) {
      val r = (value as? StyleValue.Runs)?.let { v -> TextRuns(v.flags, v.dropped, v.spans.map { TextRuns.Span(it.start, it.end, it.styles) }) }
      runs = r?.takeUnless { it.isEmpty }
      runs?.reportDropped()
      // Kept among the values too: a text with runs and no other style still has its text built by this class.
      if (runs == null) extra?.remove(style) else putExtra(style, value)
      return
    }
    notDrawn[style]?.let { name ->
      if (value != StyleValue.Null) CssPaint.report("$name isn't drawn yet")
      return
    }
    if (value == StyleValue.Null) {
      setPrimitive(style, 0, 0f, 0)
      return
    }
    when (style) {
      SID.COLOR -> if (value is StyleValue.Rgba) {
        setPrimitive(style, 4, 0f, android.graphics.Color.argb(value.a, value.r, value.g, value.b))
        return
      } else {
        primMask = primMask and BIT_COLOR_ARGB.inv()
      }
      SID.FONT_SIZE -> if (value is StyleValue.Number) {
        setPrimitive(style, 1, value.value, 0)
        return
      } else {
        primMask = primMask and BIT_FONT_SIZE_PT.inv()
      }
      SID.FONT_WEIGHT -> if (value is StyleValue.Number) {
        setPrimitive(style, 1, value.value, 0)
        return
      } else {
        primMask = primMask and BIT_FONT_WEIGHT_NUM.inv()
      }
      SID.FONT_STYLE -> if (value is StyleValue.Keyword) {
        setPrimitive(style, 3, 0f, value.code)
        return
      } else {
        primMask = primMask and BIT_FONT_STYLE.inv()
      }
      SID.TEXT_ALIGN -> if (value is StyleValue.Keyword) {
        setPrimitive(style, 3, 0f, value.code)
        return
      } else {
        primMask = primMask and BIT_TEXT_ALIGN.inv()
        align = null
        alignTouched = true
      }
      SID.DIRECTION -> if (value is StyleValue.Keyword) {
        setPrimitive(style, 3, 0f, value.code)
        return
      } else {
        primMask = primMask and BIT_DIRECTION.inv()
        direction = null
        directionTouched = true
      }
      SID.LINE_CLAMP -> if (value is StyleValue.IntValue) {
        setPrimitive(style, 2, 0f, value.value)
        return
      } else {
        primMask = primMask and BIT_LINE_CLAMP.inv()
      }
      SID.TEXT_WRAP_MODE -> if (value is StyleValue.Keyword) {
        setPrimitive(style, 3, 0f, value.code)
        return
      } else {
        primMask = primMask and BIT_TEXT_WRAP_MODE.inv()
      }
      SID.TEXT_OVERFLOW -> if (value is StyleValue.Keyword) {
        setPrimitive(style, 3, 0f, value.code)
        return
      } else {
        primMask = primMask and BIT_TEXT_OVERFLOW.inv()
      }
      SID.TEXT_TRANSFORM -> if (value is StyleValue.Keyword) {
        setPrimitive(style, 3, 0f, value.code)
        return
      } else {
        primMask = primMask and BIT_TEXT_TRANSFORM.inv()
      }
      SID.HYPHENS -> if (value is StyleValue.Keyword) {
        setPrimitive(style, 3, 0f, value.code)
        return
      } else {
        primMask = primMask and BIT_HYPHENS.inv()
      }
      SID.LINE_HEIGHT -> if (value is StyleValue.Number) {
        setPrimitive(style, 1, value.value, 0)
        return
      } else {
        primMask = primMask and BIT_LINE_HEIGHT_PT.inv()
      }
      SID.LETTER_SPACING -> if (value is StyleValue.Number) {
        setPrimitive(style, 1, value.value, 0)
        return
      } else {
        primMask = primMask and BIT_LETTER_SPACING_PT.inv()
      }
    }
    putExtra(style, value)
  }

  /** The style as it was set (`Null`: not set). */
  fun model(style: Int): StyleValue =
    when (style) {
      SID.COLOR -> if (hasBit(BIT_COLOR_ARGB)) argbToRgba(colorArgb) else extraOf(SID.COLOR) ?: StyleValue.Null
      SID.FONT_SIZE -> if (hasBit(BIT_FONT_SIZE_PT)) StyleValue.Number(fontSizePt) else extraOf(SID.FONT_SIZE) ?: StyleValue.Null
      SID.FONT_WEIGHT -> if (hasBit(BIT_FONT_WEIGHT_NUM)) StyleValue.Number(fontWeightNum) else extraOf(SID.FONT_WEIGHT) ?: StyleValue.Null
      SID.FONT_STYLE -> if (hasBit(BIT_FONT_STYLE)) StyleValue.Keyword(fontStyleCode) else extraOf(SID.FONT_STYLE) ?: StyleValue.Null
      SID.TEXT_ALIGN -> if (hasBit(BIT_TEXT_ALIGN)) StyleValue.Keyword(align ?: 0) else extraOf(SID.TEXT_ALIGN) ?: StyleValue.Null
      SID.DIRECTION -> if (hasBit(BIT_DIRECTION)) StyleValue.Keyword(direction ?: 0) else extraOf(SID.DIRECTION) ?: StyleValue.Null
      SID.LINE_CLAMP -> if (hasBit(BIT_LINE_CLAMP)) StyleValue.IntValue(lineClampVal) else extraOf(SID.LINE_CLAMP) ?: StyleValue.Null
      SID.TEXT_WRAP_MODE -> if (hasBit(BIT_TEXT_WRAP_MODE)) StyleValue.Keyword(textWrapModeCode) else extraOf(SID.TEXT_WRAP_MODE) ?: StyleValue.Null
      SID.TEXT_OVERFLOW -> if (hasBit(BIT_TEXT_OVERFLOW)) StyleValue.Keyword(textOverflowCode) else extraOf(SID.TEXT_OVERFLOW) ?: StyleValue.Null
      SID.TEXT_TRANSFORM -> if (hasBit(BIT_TEXT_TRANSFORM)) StyleValue.Keyword(textTransformCode) else extraOf(SID.TEXT_TRANSFORM) ?: StyleValue.Null
      SID.HYPHENS -> if (hasBit(BIT_HYPHENS)) StyleValue.Keyword(hyphensCode) else extraOf(SID.HYPHENS) ?: StyleValue.Null
      SID.LINE_HEIGHT -> if (hasBit(BIT_LINE_HEIGHT_PT)) StyleValue.Number(lineHeightPt) else extraOf(SID.LINE_HEIGHT) ?: StyleValue.Null
      SID.LETTER_SPACING -> if (hasBit(BIT_LETTER_SPACING_PT)) StyleValue.Number(letterSpacingPt) else extraOf(SID.LETTER_SPACING) ?: StyleValue.Null
      else -> extraOf(style) ?: StyleValue.Null
    }

  /** `color` in motion: a transition's or a key frame's value, shown over the model's. */
  private var shownColor: StyleValue? = null

  /** The label's own text color: what NitroUI set, before CSS. */
  fun platformColor(label: TextView?): Int? = platform?.colors?.defaultColor ?: label?.currentTextColor

  private fun resolvedColor(override: StyleValue?, traits: () -> Colors.Traits): Int? {
    if (override != null) return Colors.color(override, traits())
    if (hasBit(BIT_COLOR_ARGB)) return colorArgb
    return extraOf(SID.COLOR)?.let { Colors.color(it, traits()) }
  }

  /**
   * Shows the text's color in motion (`null`: no longer in motion, the model's color shows). Only
   * the color is written: nothing of the text is laid out again for a frame of a color.
   */
  fun showColor(value: StyleValue?, label: TextView) {
    shownColor = value
    val base = platform ?: Platform(label).also { platform = it }
    val color = resolvedColor(value) { Colors.traits(label) }
    if (color != null) {
      if (label.currentTextColor != color || label.textColors.isStateful) label.setTextColor(color)
    } else if (label.textColors != base.colors) {
      label.setTextColor(base.colors)
    }
    // Nothing else is styled and nothing is in motion any more: the label is NitroUI's alone again.
    if (value == null && isEmpty) platform = null
  }

  private fun keyword(style: Int, default: Int = 0): Int =
    when (style) {
      SID.FONT_STYLE -> if (hasBit(BIT_FONT_STYLE)) fontStyleCode else (extraOf(style) as? StyleValue.Keyword)?.code ?: default
      SID.TEXT_TRANSFORM -> if (hasBit(BIT_TEXT_TRANSFORM)) textTransformCode else (extraOf(style) as? StyleValue.Keyword)?.code ?: default
      SID.HYPHENS -> if (hasBit(BIT_HYPHENS)) hyphensCode else (extraOf(style) as? StyleValue.Keyword)?.code ?: default
      else -> (extraOf(style) as? StyleValue.Keyword)?.code ?: default
    }

  private fun showsOwn(label: TextView): Boolean {
    val text = label.text as? Spanned ?: return false
    return text.getSpanStart(Mark) >= 0
  }

  /** NitroUI set the label's text: it is the platform's from now on. */
  fun platformChanged(label: TextView) {
    if (showsOwn(label)) return
    platformText = label.text
  }

  fun apply(label: TextView) {
    val own = showsOwn(label)
    if (isEmpty) {
      val moving = shownColor
      platform?.let { restore(label, it, if (own) platformText else label.text) }
      platform = null
      platformText = null
      // A color in motion on a label nothing else styles stays shown.
      if (moving != null) showColor(moving, label)
      return
    }
    val base = platform ?: Platform(label).also { platform = it }
    if (!own) platformText = label.text
    val density = label.resources.displayMetrics.density
    var cachedTraits: Colors.Traits? = null
    val getTraits: () -> Colors.Traits = { cachedTraits ?: Colors.traits(label).also { cachedTraits = it } }

    // Color.
    val color = resolvedColor(shownColor, getTraits)
    if (color != null) {
      if (label.currentTextColor != color || label.textColors.isStateful) label.setTextColor(color)
    } else if (label.textColors != base.colors) {
      label.setTextColor(base.colors)
    }

    // Size.
    val sizePx =
      if (hasBit(BIT_FONT_SIZE_PT)) {
        TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, maxOf(fontSizePt, 1f), label.resources.displayMetrics)
      } else {
        when (val s = extraOf(SID.FONT_SIZE)) {
          is StyleValue.Number -> TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, maxOf(s.value, 1f), label.resources.displayMetrics)
          is StyleValue.TextStyle ->
            TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, textStyleSizes.getOrElse(s.code) { 17f }, label.resources.displayMetrics)
          else -> base.sizePx
        }
      }
    if (label.textSize != sizePx) label.setTextSize(TypedValue.COMPLEX_UNIT_PX, sizePx)

    // Face.
    val typeface = typeface(base.typeface)
    if (label.typeface != typeface) label.typeface = typeface

    // Letter spacing: em of the size drawn.
    val spacing =
      if (hasBit(BIT_LETTER_SPACING_PT)) {
        letterSpacingPt * density / sizePx
      } else {
        when (val v = extraOf(SID.LETTER_SPACING)) {
          is StyleValue.Number -> v.value * density / sizePx
          is StyleValue.Em -> v.value
          else -> null
        }
      }
    setIfChanged(label.letterSpacing, spacing ?: base.letterSpacing) { label.letterSpacing = it }

    // Decorations. An underline in a color of its own is a span (below); the text's own underline
    // flag draws it in the text's color. With a thickness, an underline offset or an overline the painter draws the
    // lines itself (DecorationLines.kt), none of the paint's.
    var flags = base.paintFlags and (Paint.UNDERLINE_TEXT_FLAG or Paint.STRIKE_THRU_TEXT_FLAG).inv()
    var underline: Int? = null
    val decLine = keyword(SID.TEXT_DECORATION_LINE)
    val ownLines = decLine != 0 &&
      (hasExtra(SID.TEXT_DECORATION_THICKNESS) || hasExtra(SID.TEXT_UNDERLINE_OFFSET) || decLine and 4 != 0)
    if (ownLines || lines != null) {
      drawLines(label, ownLines, sizePx, density, if (ownLines) getTraits() else null)
    }
    if (ownLines) {
      // The painter's own lines.
    } else if (hasExtra(SID.TEXT_DECORATION_LINE)) {
      val ink = (shownDecoration ?: extraOf(SID.TEXT_DECORATION_COLOR))?.let { Colors.color(it, getTraits()) }
      if (decLine and 1 != 0) {
        if (ink != null && Build.VERSION.SDK_INT >= 29) underline = ink else flags = flags or Paint.UNDERLINE_TEXT_FLAG
      }
      if (decLine and 2 != 0) flags = flags or Paint.STRIKE_THRU_TEXT_FLAG
      if (ink != null) {
        if (Build.VERSION.SDK_INT < 29) CssPaint.report("text-decoration-color needs Android 10 (API 29) or later")
        if (decLine and 2 != 0) CssPaint.report("text-decoration-color: a line through the text is drawn in the text's color on Android")
      }
    } else {
      flags = base.paintFlags
    }
    if (label.paintFlags != flags) label.paintFlags = flags
    if (keyword(SID.TEXT_DECORATION_STYLE) != 0 && !ownLines) CssPaint.report("text-decoration-style isn't drawn on Android yet (except with a thickness or an offset)")

    // `white-space: nowrap`: one line that never wraps (a TextView that scrolls horizontally lays its text out on one
    // line), cut at the box's edge, with an ellipsis where `text-overflow` asks for one and the box clips.
    val nowrap = hasBit(BIT_TEXT_WRAP_MODE) || hasExtra(SID.TEXT_WRAP_MODE)
    if (nowrap != scrollsOneLine) {
      label.setHorizontallyScrolling(nowrap)
      scrollsOneLine = nowrap
    }
    if (nowrap) {
      if (label.maxLines != 1) label.maxLines = 1
      val end = if ((hasBit(BIT_TEXT_OVERFLOW) || hasExtra(SID.TEXT_OVERFLOW)) && clipsInline) TextUtils.TruncateAt.END else null
      if (label.ellipsize != end) label.ellipsize = end
    } else if (hasBit(BIT_LINE_CLAMP)) {
      val n = lineClampVal.coerceAtLeast(0)
      label.maxLines = if (n == 0) Int.MAX_VALUE else n
      label.ellipsize = if (n > 0) TextUtils.TruncateAt.END else base.ellipsize
    } else {
      when (val clamp = extraOf(SID.LINE_CLAMP)) {
        is StyleValue.IntValue -> {
          val n = clamp.value.coerceAtLeast(0)
          label.maxLines = if (n == 0) Int.MAX_VALUE else n
          label.ellipsize = if (n > 0) TextUtils.TruncateAt.END else base.ellipsize
        }
        else -> {
          if (label.maxLines != base.maxLines) label.maxLines = base.maxLines
          if (label.ellipsize != base.ellipsize) label.ellipsize = base.ellipsize
        }
      }
    }

    // Hyphens: none 0, manual 1, auto 2.
    val hyphenation =
      if (hasBit(BIT_HYPHENS)) {
        if (hyphensCode == 2) Layout.HYPHENATION_FREQUENCY_NORMAL else Layout.HYPHENATION_FREQUENCY_NONE
      } else {
        when (extraOf(SID.HYPHENS)) {
          null -> base.hyphenation
          else -> if (keyword(SID.HYPHENS) == 2) Layout.HYPHENATION_FREQUENCY_NORMAL else Layout.HYPHENATION_FREQUENCY_NONE
        }
      }
    setIfChanged(label.hyphenationFrequency, hyphenation) { label.hyphenationFrequency = it }
    if (hasExtra(SID.WORD_BREAK)) CssPaint.report("word-break isn't applied on Android yet")

    // Writing direction: set `textDirection` natively, override `CssTextView.getTextDirection()`
    // for nested texts, and on plain `TextView`s in apps without `android:supportsRtl="true"`
    // (where AOSP `View.resolveTextDirection()` falls back to `FIRSTSTRONG_LTR`) apply a zero-width
    // directional mark via `TransformationMethod` so `label.text` itself stays untouched.
    val wantTextDir =
      when (direction) {
        CssDirection.RTL.code -> View.TEXT_DIRECTION_RTL
        CssDirection.LTR.code -> View.TEXT_DIRECTION_LTR
        else -> base.textDirection
      }
    if (label is CssTextView) {
      label.cssTextDirection = if (direction != null) wantTextDir else null
    }
    if (label.textDirection != wantTextDir) label.textDirection = wantTextDir
    if (label !is EditText && label !is CssTextView) {
      val supportsRtl = (label.context.applicationInfo.flags and ApplicationInfo.FLAG_SUPPORTS_RTL) != 0
      val cur = label.transformationMethod as? DirectionTransformationMethod
      if (!supportsRtl && direction != null) {
        val wantRtl = direction == CssDirection.RTL.code
        if (cur == null || cur.rtl != wantRtl) {
          label.transformationMethod = DirectionTransformationMethod(wantRtl, base.transformationMethod)
        }
      } else if (cur != null) {
        label.transformationMethod = base.transformationMethod
      }
    }
    // EditText isn't synced through PaintBridge's HybridLabelSpec: apply its horizontal gravity directly.
    // When CSS sets `direction` without `text-align`, only override default `Gravity.START` / unset
    // alignment (matching iOS's `.natural` check) so an explicit platform alignment is preserved.
    if (label is EditText && (alignTouched || directionTouched)) {
      val cssRtl = direction == CssDirection.RTL.code
      val baseHoriz = base.gravity and Gravity.RELATIVE_HORIZONTAL_GRAVITY_MASK
      val defaultHoriz = baseHoriz == 0 || baseHoriz == Gravity.START
      val horizontal =
        when (align?.let { CssTextAlign.fromCode(it) }) {
          CssTextAlign.START -> if (cssRtl) Gravity.RIGHT else Gravity.LEFT
          CssTextAlign.END -> if (cssRtl) Gravity.LEFT else Gravity.RIGHT
          CssTextAlign.LEFT -> Gravity.LEFT
          CssTextAlign.RIGHT -> Gravity.RIGHT
          CssTextAlign.CENTER -> Gravity.CENTER_HORIZONTAL
          CssTextAlign.JUSTIFY -> if (cssRtl) Gravity.RIGHT else Gravity.LEFT
          null -> if (direction != null && defaultHoriz) (if (cssRtl) Gravity.RIGHT else Gravity.LEFT) else baseHoriz
        }
      val aligned = (label.gravity and Gravity.RELATIVE_HORIZONTAL_GRAVITY_MASK.inv()) or horizontal
      if (label.gravity != aligned) label.gravity = aligned
    }

    // Font features and variations.
    setIfChanged(label.fontFeatureSettings, features() ?: base.features) { label.fontFeatureSettings = it }
    if (Build.VERSION.SDK_INT >= 26) {
      setIfChanged(label.fontVariationSettings, variations() ?: base.variations) { label.fontVariationSettings = it }
    }

    // The text: NitroUI's string, transformed, with the spans CSS needs. When CSS needs neither (no `text-transform`,
    // line height, indent or underline color), NitroUI's own text stays shown as it is: rebuilding and setting a copy
    // of it for every styled text made the label lay its text out again for nothing.
    val platformText = platformText
    val hasLineHeight = hasBit(BIT_LINE_HEIGHT_PT) || hasExtra(SID.LINE_HEIGHT)
    val lineHeightPx =
      if (hasBit(BIT_LINE_HEIGHT_PT)) {
        lineHeightPt * density
      } else {
        when (val v = extraOf(SID.LINE_HEIGHT)) {
          is StyleValue.Number -> v.value * density
          is StyleValue.Em -> v.value * sizePx
          else -> null
        }
      }
    val indent = extraOf(SID.TEXT_INDENT) as? StyleValue.Numbers
    val runs = runs?.takeIf { it.spans.isNotEmpty() }
    if (runs == null) shownPieces = emptyList()
    if (keyword(SID.TEXT_TRANSFORM) == 0 && lineHeightPx == null && indent == null && underline == null && runs == null) {
      decoration = null
      if (own) label.text = platformText ?: ""
      return
    }
    val source = (platformText ?: "").toString()
    // With runs the string is made piece by piece: a run's `text-transform` is its own, and its span goes over
    // what its piece became.
    val pieces = if (runs == null) null else runPieces(source, runs, base, label.resources.displayMetrics, getTraits())
    val text = SpannableString(pieces?.first ?: transform(source))
    pieces?.second?.forEach { (span, start, end) -> text.setSpan(span, start, end, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE) }
    if (platformText is Spanned && !hasLineHeight) {
      // NitroUI's own spans (its `lineHeight` prop) stay where CSS doesn't set one.
      val spanned = platformText
      if (spanned.length == text.length) {
        for (span in spanned.getSpans(0, spanned.length, Any::class.java)) {
          text.setSpan(span, spanned.getSpanStart(span), spanned.getSpanEnd(span), spanned.getSpanFlags(span))
        }
      }
    }
    if (lineHeightPx != null) text.setSpan(CssLineHeight(ceil(lineHeightPx).toInt()), 0, text.length, Spanned.SPAN_INCLUSIVE_INCLUSIVE)
    indent?.values?.let { n ->
      val points = n.firstOrNull() ?: 0f
      val hanging = n.getOrNull(1)?.let { it != 0f } ?: false
      val px = (points * density).roundToInt()
      val (first, rest) = if (hanging) 0 to px else px to 0
      text.setSpan(LeadingMarginSpan.Standard(first, rest), 0, text.length, Spanned.SPAN_INCLUSIVE_INCLUSIVE)
    }
    decoration = underline?.let { CssUnderline(it).also { span -> text.setSpan(span, 0, text.length, Spanned.SPAN_INCLUSIVE_INCLUSIVE) } }
    text.setSpan(Mark, 0, text.length, Spanned.SPAN_INCLUSIVE_INCLUSIVE)
    label.text = text
  }

  /**
   * `text-decoration-color` on an underline: the paint's own underline color and thickness (API 29),
   * which a text draws beside, and independently of, its underline flag. The thickness is the
   * font's, as the flag's line has.
   */
  private class CssUnderline(var color: Int) : CharacterStyle(), UpdateAppearance {
    override fun updateDrawState(tp: TextPaint) {
      if (Build.VERSION.SDK_INT < 29) return
      // The font's thickness, read before the color is set: with a color set, a TextPaint answers
      // its own (still zero) thickness instead.
      val thickness = tp.getUnderlineThickness()
      tp.underlineColor = color
      tp.underlineThickness = thickness
    }
  }

  /** The underline span of the text shown, while its color is its own. */
  private var decoration: CssUnderline? = null

  /** The decoration lines the painter draws itself, in the label's overlay (DecorationLines.kt). */
  private var lines: DecorationLines? = null

  private fun drawLines(label: TextView, on: Boolean, sizePx: Float, density: Float, traits: Colors.Traits?) {
    if (!on) {
      lines?.let { label.overlay.remove(it) }
      lines = null
      return
    }
    val resolvedTraits = traits ?: Colors.traits(label)
    val d = lines ?: DecorationLines(label).also {
      lines = it
      label.overlay.add(it)
    }
    d.setBounds(0, 0, label.width, label.height)
    d.line = keyword(SID.TEXT_DECORATION_LINE)
    d.style = keyword(SID.TEXT_DECORATION_STYLE)
    val decColor = (shownDecoration ?: extraOf(SID.TEXT_DECORATION_COLOR))?.let { Colors.color(it, resolvedTraits) }
    d.color = decColor ?: resolvedColor(null) { resolvedTraits } ?: label.currentTextColor
    fun px(v: StyleValue?): Float? =
      when (v) {
        is StyleValue.Number -> v.value * density
        is StyleValue.Em -> v.value * sizePx
        else -> null
      }
    d.thicknessPx = px(extraOf(SID.TEXT_DECORATION_THICKNESS))?.coerceAtLeast(0f)
    d.offsetPx = px(extraOf(SID.TEXT_UNDERLINE_OFFSET))
    d.invalidateSelf()
    label.invalidate()
  }

  /** The label's size changed: its own lines follow. */
  fun resized(label: TextView) {
    lines?.let {
      it.setBounds(0, 0, label.width, label.height)
      label.invalidate()
    }
  }

  /** `text-decoration-color` in motion, shown over the model's. */
  private var shownDecoration: StyleValue? = null

  /**
   * Shows the decoration lines' color in motion (`null`: no longer in motion). A frame of a color
   * only recolors the span that is there; the text is built again when the underline starts or
   * stops having a color of its own.
   */
  fun showDecorationColor(value: StyleValue?, label: TextView) {
    shownDecoration = value
    val ink = (value ?: extraOf(SID.TEXT_DECORATION_COLOR))?.let { Colors.color(it, Colors.traits(label)) }
    val span = decoration
    if (span != null && ink != null) {
      if (span.color != ink) {
        span.color = ink
        label.invalidate()
      }
    } else if ((span != null) != (ink != null) && !isEmpty) {
      apply(label)
    }
  }

  /** What the face chosen last asks the label to set beside the typeface (a face of `@font-face`: its axes and features). */
  private var face: FontResolve.Result? = null

  /** The face: the first family Android has, with the weight and style ([FontResolve.typeface]). */
  internal fun typeface(base: Typeface?): Typeface {
    val families = (extraOf(SID.FONT_FAMILY) as? StyleValue.Families)?.families ?: emptyList()
    val italic = keyword(SID.FONT_STYLE) == 1
    val hasWeight = hasBit(BIT_FONT_WEIGHT_NUM) || hasExtra(SID.FONT_WEIGHT)
    val fontSizeExtra = extraOf(SID.FONT_SIZE)
    val weight =
      if (hasBit(BIT_FONT_WEIGHT_NUM)) {
        fontWeightNum.roundToInt().coerceIn(1, 1000)
      } else {
        when (val w = extraOf(SID.FONT_WEIGHT)) {
          is StyleValue.Number -> w.value.roundToInt().coerceIn(1, 1000)
          is StyleValue.TextStyle -> textStyleWeights.getOrElse(w.code) { 400 }
          else ->
            when (fontSizeExtra) {
              is StyleValue.TextStyle -> textStyleWeights.getOrElse(fontSizeExtra.code) { 400 }
              else -> base?.let { if (Build.VERSION.SDK_INT >= 28) it.weight else if (it.isBold) 700 else 400 } ?: 400
            }
        }
      }
    val stretch = (extraOf(SID.FONT_WIDTH) as? StyleValue.Number)?.value?.takeIf { it > 0 } ?: 100f
    val styled = hasWeight || italic || fontSizeExtra is StyleValue.TextStyle
    if (families.isEmpty()) {
      face = null
      val resolvedBase = base ?: Typeface.DEFAULT
      return if (!styled) resolvedBase else CssFonts.styled(resolvedBase, weight, italic)
    }
    val result = FontResolve.typeface(families, weight, italic, stretch, base, styled)
    face = result
    return result.typeface
  }

  private fun copyStylesInto(own: LabelText) {
    own.primMask = primMask
    own.colorArgb = colorArgb
    own.fontSizePt = fontSizePt
    own.fontWeightNum = fontWeightNum
    own.fontStyleCode = fontStyleCode
    own.align = align
    own.direction = direction
    own.lineClampVal = lineClampVal
    own.textWrapModeCode = textWrapModeCode
    own.textOverflowCode = textOverflowCode
    own.textTransformCode = textTransformCode
    own.hyphensCode = hyphensCode
    own.lineHeightPt = lineHeightPt
    own.letterSpacingPt = letterSpacingPt
    extra?.let { src ->
      val copy = HashMap(src)
      copy.remove(SID.RUNS)
      if (copy.isNotEmpty()) own.extra = copy
    }
  }

  /**
   * The label's string with each run's piece transformed by the run's own `text-transform`, and for every piece its
   * span with where it ends up in that string. A run's styles are the text's with the run's laid over: resolved by
   * a copy of this class's values, so a run's face, features and variations come from the same code as a text's.
   */
  private fun runPieces(
    source: String,
    runs: TextRuns,
    base: Platform,
    metrics: android.util.DisplayMetrics,
    traits: Colors.Traits,
  ): Pair<String, List<Triple<CssRunSpan, Int, Int>>> {
    val density = metrics.density
    val out = StringBuilder()
    val spans = ArrayList<Triple<CssRunSpan, Int, Int>>()
    val map = ArrayList<IntArray>()
    var at = 0
    // What is outside every span: the text's own.
    fun plain(to: Int) {
      if (to <= at) return
      val from = out.length
      out.append(transform(source.substring(at, to)))
      map.add(intArrayOf(from, out.length, at, to))
    }
    for (span in runs.spans) {
      val start = span.start.coerceIn(at, source.length)
      val end = span.end.coerceAtMost(source.length)
      if (end <= start) continue
      plain(start)
      val own = LabelText()
      copyStylesInto(own)
      val touched = HashSet<Int>()
      var color: StyleValue? = null
      var background: StyleValue? = null
      var opacity = 1f
      for (r in span.styles) {
        touched.add(r.id)
        when (r.id) {
          SID.COLOR -> color = r.value.takeUnless { it == StyleValue.Null }
          SID.BACKGROUND_COLOR -> background = r.value.takeUnless { it == StyleValue.Null }
          SID.OPACITY -> opacity = ((r.value as? StyleValue.Number)?.value ?: 1f).coerceIn(0f, 1f)
          else -> own.set(r.id, r.value)
        }
      }
      fun any(vararg ids: Int) = ids.any { it in touched }
      val ownSizePx =
        if (own.hasBit(BIT_FONT_SIZE_PT)) {
          TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, maxOf(own.fontSizePt, 1f), metrics)
        } else {
          when (val s = own.extraOf(SID.FONT_SIZE)) {
            is StyleValue.Number -> TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, maxOf(s.value, 1f), metrics)
            is StyleValue.TextStyle -> TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, textStyleSizes.getOrElse(s.code) { 17f }, metrics)
            else -> base.sizePx
          }
        }
      val sized = any(SID.FONT_SIZE)
      val faced = any(SID.FONT_FAMILY, SID.FONT_WEIGHT, SID.FONT_STYLE, SID.FONT_WIDTH, SID.FONT_SIZE)
      val letterSpacing =
        if (!any(SID.LETTER_SPACING, SID.FONT_SIZE)) null
        else if (own.hasBit(BIT_LETTER_SPACING_PT)) own.letterSpacingPt * density / ownSizePx
        else
          when (val v = own.extraOf(SID.LETTER_SPACING)) {
            is StyleValue.Number -> v.value * density / ownSizePx
            is StyleValue.Em -> v.value
            else -> base.letterSpacing
          }
      val variants = any(
        SID.FONT_VARIANT_NUMERIC, SID.FONT_VARIANT_CAPS, SID.FONT_VARIANT_LIGATURES, SID.FONT_VARIANT_POSITION,
        SID.FONT_FEATURE_SETTINGS, SID.FONT_KERNING,
      )
      val decorated = any(SID.TEXT_DECORATION_LINE, SID.TEXT_DECORATION_COLOR, SID.TEXT_DECORATION_STYLE)
      val line = own.keyword(SID.TEXT_DECORATION_LINE)
      fun applyOpacity(c: Int): Int =
        if (opacity < 1f) (c and 0x00ffffff) or ((((c ushr 24) and 0xff) * opacity).roundToInt() shl 24) else c
      fun ink(v: StyleValue?): Int? = v?.let { Colors.color(it, traits) }?.let(::applyOpacity)
      val runColor = ink(color) ?: if (opacity < 1f) resolvedColor(shownColor) { traits }?.let(::applyOpacity) else null
      val run =
        CssRunSpan(
          color = runColor,
          sizePx = ownSizePx.takeIf { sized },
          typeface = if (faced) own.typeface(base.typeface) else null,
          letterSpacing = letterSpacing,
          features = if (variants) own.features() ?: "" else null,
          variations = if (any(SID.FONT_VARIATION_SETTINGS, SID.FONT_WIDTH)) own.variations() ?: "" else null,
          underline = if (decorated) line and 1 != 0 else null,
          strike = if (decorated) line and 2 != 0 else null,
          underlineColor = if (decorated) ink(own.extraOf(SID.TEXT_DECORATION_COLOR)) else null,
          background = ink(background),
        )
      if (decorated && line and 4 != 0) CssPaint.report("an overline on a nested Text isn't drawn")
      val from = out.length
      out.append(own.transform(source.substring(start, end)))
      spans.add(Triple(run, from, out.length))
      map.add(intArrayOf(from, out.length, start, end))
      at = end
    }
    plain(source.length)
    shownPieces = map
    return out.toString() to spans
  }

  /** The variants, `font-kerning` and `font-feature-settings` as OpenType features (iOS's `FontFeatures.features`). */
  private fun features(): String? {
    val numeric = keyword(SID.FONT_VARIANT_NUMERIC)
    val caps = keyword(SID.FONT_VARIANT_CAPS)
    val l = keyword(SID.FONT_VARIANT_LIGATURES)
    val pos = keyword(SID.FONT_VARIANT_POSITION)
    val kerning = keyword(SID.FONT_KERNING)
    val declaredTags = (extraOf(SID.FONT_FEATURE_SETTINGS) as? StyleValue.TagValues)?.tags
    val faceFeatures = face?.features
    if (numeric == 0 && caps == 0 && l == 0 && pos == 0 && kerning != 2 &&
      declaredTags.isNullOrEmpty() && faceFeatures.isNullOrEmpty()
    ) {
      return null
    }
    val out = ArrayList<Pair<String, Int>>()
    if (numeric != 0) {
      if (numeric and 1 != 0) out += "lnum" to 1
      if (numeric and 2 != 0) out += "onum" to 1
      if (numeric and 4 != 0) out += "pnum" to 1
      if (numeric and 8 != 0) out += "tnum" to 1
      if (numeric and 16 != 0) out += "frac" to 1
      if (numeric and 32 != 0) out += "afrc" to 1
      if (numeric and 64 != 0) out += "ordn" to 1
      if (numeric and 128 != 0) out += "zero" to 1
    }
    when (caps) {
      1 -> out += "smcp" to 1
      2 -> out += listOf("c2sc" to 1, "smcp" to 1)
      3 -> out += "pcap" to 1
      4 -> out += listOf("c2pc" to 1, "pcap" to 1)
      5 -> out += "unic" to 1
      6 -> out += "titl" to 1
    }
    if (l and 256 != 0) {
      out += listOf("liga" to 0, "clig" to 0, "dlig" to 0, "hlig" to 0, "calt" to 0)
    } else if (l != 0) {
      if (l and 1 != 0) out += listOf("liga" to 1, "clig" to 1)
      if (l and 2 != 0) out += listOf("liga" to 0, "clig" to 0)
      if (l and 4 != 0) out += "dlig" to 1
      if (l and 8 != 0) out += "dlig" to 0
      if (l and 16 != 0) out += "hlig" to 1
      if (l and 32 != 0) out += "hlig" to 0
      if (l and 64 != 0) out += "calt" to 1
      if (l and 128 != 0) out += "calt" to 0
    }
    when (pos) {
      1 -> out += "subs" to 1
      2 -> out += "sups" to 1
    }
    // `font-kerning: none`: no pair kerned.
    if (kerning == 2) out += "kern" to 0
    if (declaredTags != null) {
      for (t in declaredTags) {
        val tag = tagName(t.tag) ?: continue
        out += tag to Math.round(t.value)
      }
    }
    // The face's own `font-feature-settings` under the element's: a tag set here replaces the face's.
    if (!faceFeatures.isNullOrEmpty()) {
      val mine = out.map { it.first }.toSet()
      out.addAll(0, faceFeatures.filter { it.first !in mine }.map { it.first to Math.round(it.second) })
    }
    if (out.isEmpty()) return null
    // A tag set twice: its last value, at its first place.
    val last = out.associate { it }
    return out.map { it.first }.distinct().joinToString(", ") { "'$it' ${last[it]}" }
  }

  /** `font-variation-settings` and `font-width` (the `wdth` axis; the settings win over it). */
  private fun variations(): String? {
    val width = (extraOf(SID.FONT_WIDTH) as? StyleValue.Number)?.value?.takeIf { it > 0 && it != 100f }
    val declaredTags = (extraOf(SID.FONT_VARIATION_SETTINGS) as? StyleValue.TagValues)?.tags
    if (width == null && declaredTags.isNullOrEmpty()) return null
    val axes = LinkedHashMap<String, Float>()
    if (width != null) axes["wdth"] = width
    if (declaredTags != null) {
      for (t in declaredTags) {
        tagName(t.tag)?.let { axes[it] = t.value }
      }
    }
    if (axes.isEmpty()) return null
    // The label's settings replace the typeface's own: the axes a variable face of `@font-face` is used at go
    // with them, under the element's.
    val faceAxes = face?.axes
    val all = if (faceAxes.isNullOrEmpty()) axes else LinkedHashMap<String, Float>(faceAxes).apply { putAll(axes) }
    return all.entries.joinToString(", ") { "'${it.key}' ${it.value}" }
  }

  private fun tagName(bytes: List<Int>): String? =
    if (bytes.size == 4 && bytes.all { it in 0x20 until 0x7F }) bytes.joinToString("") { it.toChar().toString() } else null

  /** `text-transform`: none 0, uppercase 1, lowercase 2, capitalize 3, in the user's locale. */
  private fun transform(s: String): String =
    when (keyword(SID.TEXT_TRANSFORM)) {
      1 -> s.uppercase(Locale.getDefault())
      2 -> s.lowercase(Locale.getDefault())
      3 -> {
        val out = StringBuilder()
        var atWordStart = true
        for (ch in s) {
          if (ch.isLetterOrDigit()) {
            out.append(if (atWordStart) ch.toString().uppercase(Locale.getDefault()) else ch.toString())
            atWordStart = false
          } else {
            out.append(ch)
            atWordStart = ch.isWhitespace() || ch == '-'
          }
        }
        out.toString()
      }
      else -> s
    }

  /** Every text style is `null` again: NitroUI's text as it set it. */
  private fun restore(label: TextView, p: Platform, text: CharSequence?) {
    label.setTextColor(p.colors)
    label.setTextSize(TypedValue.COMPLEX_UNIT_PX, p.sizePx)
    label.typeface = p.typeface
    setIfChanged(label.letterSpacing, p.letterSpacing) { label.letterSpacing = it }
    label.paintFlags = p.paintFlags
    label.maxLines = p.maxLines
    label.ellipsize = p.ellipsize
    setIfChanged(label.hyphenationFrequency, p.hyphenation) { label.hyphenationFrequency = it }
    setIfChanged(label.fontFeatureSettings, p.features) { label.fontFeatureSettings = it }
    if (Build.VERSION.SDK_INT >= 26) setIfChanged(label.fontVariationSettings, p.variations) { label.fontVariationSettings = it }
    if (label is CssTextView) label.cssTextDirection = null
    if (label.textDirection != p.textDirection) label.textDirection = p.textDirection
    if (label.transformationMethod is DirectionTransformationMethod) label.transformationMethod = p.transformationMethod
    if (label is EditText && label.gravity != p.gravity) label.gravity = p.gravity
    label.text = text
  }

  /**
   * Forces UAX #9 paragraph base direction on a plain `TextView` when the host app does not declare
   * `android:supportsRtl="true"` (in which case AOSP `View.resolveTextDirection()` falls back to
   * `FIRSTSTRONG_LTR`). Prepends RLM (`\u200F`) or LRM (`\u200E`) to each paragraph in the
   * transformed text while leaving `label.text` itself untouched.
   */
  private class DirectionTransformationMethod(
    val rtl: Boolean,
    private val wrapped: TransformationMethod?,
  ) : TransformationMethod {
    override fun getTransformation(source: CharSequence?, view: View): CharSequence? {
      val base = wrapped?.getTransformation(source, view) ?: source ?: return null
      if (base.isEmpty()) return base
      val mark = if (rtl) "\u200F" else "\u200E"
      if (base is Spanned) {
        val out = SpannableStringBuilder(base)
        var i = out.length
        while (i > 0) {
          i--
          if (out[i] == '\n' && i + 1 < out.length) out.insert(i + 1, mark)
        }
        out.insert(0, mark)
        return out
      }
      val s = base.toString()
      if ('\n' !in s) return mark + s
      val out = StringBuilder(s.length + 4)
      out.append(mark)
      for (i in s.indices) {
        val ch = s[i]
        out.append(ch)
        if (ch == '\n' && i + 1 < s.length) out.append(mark)
      }
      return out.toString()
    }

    override fun onFocusChanged(
      view: View?,
      sourceText: CharSequence?,
      focused: Boolean,
      direction: Int,
      previouslyFocusedRect: Rect?,
    ) {
      wrapped?.onFocusChanged(view, sourceText, focused, direction, previouslyFocusedRect)
    }
  }

  /**
   * Sets a label property only when its value changes. A TextView compares some of them by reference (its font
   * feature settings) and asks for a layout on every set; a request made while the activity is being made again
   * stayed pending, and NitroUI's splash screen holds the new activity's window while one is.
   */
  private inline fun <T> setIfChanged(current: T, wanted: T, set: (T) -> Unit) {
    if (current != wanted) set(wanted)
  }

  /** Each line `pixels` tall with CSS's half-leading: the extra space split above and below the glyphs. */
  private class CssLineHeight(private val pixels: Int) : LineHeightSpan {
    override fun chooseHeight(
      text: CharSequence,
      start: Int,
      end: Int,
      spanstartv: Int,
      lineHeight: Int,
      fm: Paint.FontMetricsInt,
    ) {
      val leading = pixels - (fm.descent - fm.ascent)
      val above = ceil(leading / 2.0).toInt()
      fm.ascent -= above
      fm.descent += leading - above
      if (start == 0) fm.top = fm.ascent
      if (end == text.length) fm.bottom = fm.descent
    }
  }
}
