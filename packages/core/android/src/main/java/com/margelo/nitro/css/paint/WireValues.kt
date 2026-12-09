// The style values as the engine writes them (`css_paint::wire::write_style_value`) and the
// reader of a batch of `[style id][value]` records: the Kotlin side of ios/Paint/WireValues.swift.
// - One error type (`ReadError`).
// - The engine sends a view's style changes on their own (`readRecords`): no header, no record
//   lengths.
// - The catalog codes it needs are in `Codes.kt`.
// Unlike the Swift: unsigned wire integers are carried in wider signed types (`u8`, `u16` as
// `Int`, `u32` as `Long`); value types are data classes. Platform-independent: Kotlin stdlib and
// java.* only.

package com.margelo.nitro.css.paint

import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.charset.CharacterCodingException
import java.nio.charset.CodingErrorAction
import java.nio.charset.StandardCharsets

/**
 * Why a batch stopped being read. Thrown without a stack trace: it is an expected outcome of
 * reading, not a bug.
 */
internal sealed class ReadError : Exception(null, null, false, false) {
  /** A value runs past the end of the batch. */
  data object Truncated : ReadError()

  data object InvalidUtf8 : ReadError()

  data object InvalidBool : ReadError()

  /**
   * A tag (or a code inside a value) this reader doesn't know: a batch has no record lengths, so
   * the batch stops there.
   */
  data class UnknownTag(val tag: Int) : ReadError()
}

/**
 * A bounds-checked little-endian cursor over borrowed bytes: those of [bytes] from its position to
 * its limit, read with absolute gets (the buffer's own position is not moved). Nothing is aligned.
 */
internal class ByteCursor(bytes: ByteBuffer, offset: Int = bytes.position(), length: Int = bytes.limit() - offset) {
  private var base: ByteBuffer =
    if (bytes.order() === ByteOrder.LITTLE_ENDIAN) bytes else bytes.duplicate().order(ByteOrder.LITTLE_ENDIAN)
  private var start: Int = offset
  private var end: Int = length

  var pos: Int = 0
    private set

  val remaining: Int get() = end - pos

  /** Rebinds this cursor to another buffer slice without allocating when `bytes` is already little-endian. */
  fun reset(bytes: ByteBuffer, offset: Int = bytes.position(), length: Int = bytes.limit() - offset) {
    base = if (bytes.order() === ByteOrder.LITTLE_ENDIAN) bytes else bytes.duplicate().order(ByteOrder.LITTLE_ENDIAN)
    start = offset
    end = length
    pos = 0
  }

  private fun need(size: Int): Int {
    if (remaining < size) throw ReadError.Truncated
    val at = start + pos
    pos += size
    return at
  }

  fun skip(size: Int) {
    need(size)
  }

  fun u8(): Int = base.get(need(1)).toInt() and 0xFF

  fun u16(): Int = base.getShort(need(2)).toInt() and 0xFFFF

  fun u32(): Long = base.getInt(need(4)).toLong() and 0xFFFF_FFFFL

  fun f32(): Float = Float.fromBits(u32().toInt())

  /** `len:u32` + UTF-8, validated. */
  fun string(): String {
    val n = u32()
    if (n > remaining.toLong()) throw ReadError.Truncated
    val bytes = ByteArray(n.toInt())
    val at = start + pos
    for (i in bytes.indices) bytes[i] = base.get(at + i)
    pos += n.toInt()
    val decoder = StandardCharsets.UTF_8.newDecoder()
      .onMalformedInput(CodingErrorAction.REPORT)
      .onUnmappableCharacter(CodingErrorAction.REPORT)
    return try {
      decoder.decode(ByteBuffer.wrap(bytes)).toString()
    } catch (_: CharacterCodingException) {
      throw ReadError.InvalidUtf8
    }
  }

  /** `u8` 0 or 1. */
  fun bool(): Boolean = when (u8()) {
    0 -> false
    1 -> true
    else -> throw ReadError.InvalidBool
  }
}

/** A frame in pt (a layer's tile). */
internal data class Frame(val x: Float, val y: Float, val width: Float, val height: Float)

/** A computed visual style value (`css_paint::StyleValue`). */
internal sealed class StyleValue {
  /** Reset to the platform default. */
  data object Null : StyleValue()

  /** A length in pt, an opacity (0–1) or a numeric font weight. */
  data class Number(val value: Float) : StyleValue()

  /** `line-clamp` (0 = no limit). Swift's `.int(Int32)`. */
  data class IntValue(val value: Int) : StyleValue()

  /** A keyword code (`text-align`). */
  data class Keyword(val code: Int) : StyleValue()

  /** sRGB with straight alpha; each channel 0–255. */
  data class Rgba(val r: Int, val g: Int, val b: Int, val a: Int) : StyleValue()

  /** A color role code (`--label`, …). */
  data class ColorRole(val code: Int) : StyleValue()

  /** A text style code (`--font-body`, …): "as that text style". */
  data class TextStyle(val code: Int) : StyleValue()

  /** `transform` (tag 7): up to 4 functions around the view's center; none is the identity. */
  data class Transform(val functions: List<TransformFunction>) : StyleValue()

  /**
   * A color per appearance: the first entry is any / any; the color of an appearance is that of
   * the last entry matching it.
   */
  data class ColorSet(val entries: List<ColorSetEntry>) : StyleValue()

  /** A multiple of the view's own font size (`line-height`, `letter-spacing`). */
  data class Em(val value: Float) : StyleValue()

  /** A corner's horizontal and vertical radius, in pt, when they differ. */
  data class Pair(val first: Float, val second: Float) : StyleValue()

  /** `box-shadow`: the first on top; none is "no shadow". */
  data class Shadows(val shadows: List<Shadow>) : StyleValue()

  /** `font-family`, in the author's order. */
  data class Families(val families: List<FontFamily>) : StyleValue()

  /** A color outside sRGB (tag 13): display-p3, gamma-encoded, 0–1, straight alpha. */
  data class P3(val r: Float, val g: Float, val b: Float, val a: Float) : StyleValue()

  /** `color-mix()` the host evaluates (tag 14). */
  data class Mix(val mix: ColorMix) : StyleValue()

  /** A relative color the host evaluates (tag 15). */
  data class From(val from: ColorFrom) : StyleValue()

  /** `background-image`, `mask-image` (tag 16): the layers, the first on top. */
  data class Layers(val layers: List<Layer>) : StyleValue()

  /** `transform`, `translate`, `rotate`, `scale` (tag 17): the functions in order. */
  data class Transform3(val functions: List<Transform3Function>) : StyleValue()

  /** Numbers in pt (tag 18): `transform-origin`, `perspective-origin`, `text-indent`. */
  data class Numbers(val values: List<Float>) : StyleValue()

  /** `clip-path` (tag 19). */
  data class Path(val path: PathValue) : StyleValue()

  /** `font-feature-settings`, `font-variation-settings` (tag 20). */
  data class TagValues(val tags: List<TagValue>) : StyleValue()

  /** Lengths a host resolves (tag 21): `object-position`. */
  data class Lengths(val lengths: List<LengthValue>) : StyleValue()

  /** `filter`, `backdrop-filter` (tag 22); none is `none`. */
  data class Filters(val filters: List<Filter>) : StyleValue()

  /** A part's own styles (tag 23): `::placeholder` of a text field (style 194). None nested. */
  data class Records(val records: List<StyleRecord>) : StyleValue()

  /**
   * A text's styled runs (tag 24, style 195): `flags` (bit 1: the text takes touches for its runs), the style codes
   * a run declares for nothing, and the ranges of the text's string (UTF-16 units) with the styles that differ there.
   */
  data class Runs(val flags: Int, val dropped: List<Int>, val spans: List<RunSpan>) : StyleValue()

  /** Whether it is a color (tags 4, 5, 13, 14, 15): not a `ColorSet`. */
  val isColor: Boolean
    get() = when (this) {
      is Rgba, is ColorRole, is P3, is Mix, is From -> true
      else -> false
    }

  /** Whether resolving this value depends on the active theme / appearance traits. */
  val isTraitDependent: Boolean
    get() = when (this) {
      is ColorRole, is ColorSet, is Mix, is From, is TextStyle -> true
      is Shadows -> shadows.any { it.color.isTraitDependent }
      is Layers -> layers.any { layer -> layer.stops.any { it.color.isTraitDependent } }
      is Filters -> filters.any {
        when (it) {
          is Filter.DropShadow -> it.color.isTraitDependent
          is Filter.Material -> it.tint?.isTraitDependent == true
          is Filter.Amount -> false
        }
      }
      is Records -> records.any { it.value.isTraitDependent }
      is Runs -> spans.any { span -> span.styles.any { it.value.isTraitDependent } }
      else -> false
    }
}

/**
 * `color-mix(in <space> <hue>, a, b)` after CSS's normalization of the shares: `b`'s share, 0–1,
 * and the alpha multiplier.
 */
internal data class ColorMix(
  val space: Int,
  val hue: Int,
  val share: Float,
  val alpha: Float,
  val a: StyleValue,
  val b: StyleValue,
)

/**
 * A relative color: the function (`css_schema::ColorModel` code), the origin and a postfix program per
 * channel — the three of the model, then alpha.
 */
internal data class ColorFrom(
  val model: Int,
  val origin: StyleValue,
  val channels: List<List<ChannelInstruction>>,
)

/** One instruction of a channel program (`CssChannelOp`). */
internal sealed class ChannelInstruction {
  data class Channel(val index: Int) : ChannelInstruction()

  data class Number(val value: Float) : ChannelInstruction()

  data class Apply(val op: CssChannelOp) : ChannelInstruction()
}

/** What a layer of `Layers` draws. */
internal sealed class LayerImage {
  data class Linear(val x1: Float, val y1: Float, val x2: Float, val y2: Float) : LayerImage()

  data class Radial(val cx: Float, val cy: Float, val rx: Float, val ry: Float) : LayerImage()

  data class Conic(val cx: Float, val cy: Float, val from: Float) : LayerImage()

  /** An image of the stylesheet's table; `index` is the wire's `u32`. */
  data class Image(val index: Long) : LayerImage()
}

/** One stop of a gradient: its position on the gradient line and its color value. */
internal data class GradientStop(val position: Float, val color: StyleValue)

/** One layer of `Layers`, resolved by the engine after layout. Codes stay raw. */
internal data class Layer(
  val image: LayerImage,
  val repeating: Boolean = false,
  /** The first tile in the border box, pt. */
  val tile: Frame,
  val spacingX: Float = 0f,
  val spacingY: Float = 0f,
  /** `CssLayerRepeat` per axis. */
  val repeatX: Int = 0,
  val repeatY: Int = 0,
  /** `CssLayerClip`. */
  val clip: Int = 0,
  /** `CssBlendMode`. */
  val blend: Int = 0,
  /** Masks: `CssMaskMode`. */
  val mode: Int = 0,
  /** Masks: `CssMaskComposite`. */
  val composite: Int = 0,
  /** A gradient's interpolation (`css_schema::ColorSpace`, `css_schema::HueMethod`) and its stops. */
  val space: Int = 0,
  val hue: Int = 0,
  val stops: List<GradientStop> = emptyList(),
)

/**
 * One function of a `Transform3` value: lengths in pt, angles in degrees; `args` has the op's
 * arity.
 */
internal data class Transform3Function(val op: CssTransform3Op, val args: List<Float>) {
  companion object {
    fun arity(op: CssTransform3Op): Int = when (op) {
      CssTransform3Op.TRANSLATE, CssTransform3Op.SCALE -> 3
      CssTransform3Op.ROTATE -> 4
      CssTransform3Op.SKEW -> 2
      CssTransform3Op.PERSPECTIVE -> 1
      CssTransform3Op.MATRIX -> 6
      CssTransform3Op.MATRIX3D -> 16
    }
  }
}

/** One command of a `Path`, in the view's coordinates, pt. */
internal sealed class PathCommand {
  data class Move(val x: Float, val y: Float) : PathCommand()

  data class Line(val x: Float, val y: Float) : PathCommand()

  data class Cubic(val x1: Float, val y1: Float, val x2: Float, val y2: Float, val x: Float, val y: Float) :
    PathCommand()

  data object Close : PathCommand()
}

/** A computed `clip-path`: `nonzero` or `evenodd`, and its commands. */
internal data class PathValue(val evenOdd: Boolean, val commands: List<PathCommand>)

/** An OpenType tag (its four bytes in order) and its value. */
internal data class TagValue(val tag: List<Int>, val value: Float)

/** A length a host resolves: pt or a percentage. */
internal sealed class LengthValue {
  data class Pt(val value: Float) : LengthValue()

  data class Percent(val value: Float) : LengthValue()
}

/** One function of a `Filters` value. */
internal sealed class Filter {
  /** A one-number function (`blur`, `brightness`, …, `sepia`). */
  data class Amount(val op: CssFilterOp, val value: Float) : Filter()

  /** `color` is a color or a `ColorSet`. */
  data class DropShadow(val x: Float, val y: Float, val blur: Float, val color: StyleValue) : Filter()

  /** `-nuc-material(<name>[, <tint>])`. */
  data class Material(val material: Int, val tint: StyleValue?) : Filter()
}

/** One shadow of a `Shadows` value; lengths in pt. `color` is a color or a `ColorSet`. */
internal data class Shadow(
  val x: Float,
  val y: Float,
  val blur: Float,
  val spread: Float,
  val inset: Boolean,
  val color: StyleValue,
)

/** One family of a `Families` value: a generic family (`CssFontGeneric` code) or a name. */
internal sealed class FontFamily {
  data class Generic(val code: Int) : FontFamily()

  data class Named(val name: String) : FontFamily()
}

/**
 * One function of a `Transform` value (tag 7): `translate(a, b)` in pt, `scale(a, b)`, `rotate(a)`
 * in degrees.
 */
internal data class TransformFunction(val kind: Kind, val a: Float, val b: Float = 0f) {
  enum class Kind(val code: Int) {
    TRANSLATE(0),
    SCALE(1),
    ROTATE(2);

    companion object {
      fun fromCode(code: Int): Kind? = entries.firstOrNull { it.code == code }
    }
  }
}

/** One entry of a `ColorSet`: a color under a scheme and a contrast, each a code or `any`. */
internal data class ColorSetEntry(
  val scheme: Int,
  val contrast: Int,
  /** A color (`isColor`): never another set. */
  val color: StyleValue,
) {
  /** Whether the entry applies under an appearance (an unknown code matches nothing). */
  fun matches(scheme: Int, contrast: Int): Boolean {
    val sm = this.scheme == ANY || (this.scheme <= DARK && this.scheme == scheme)
    val cm = this.contrast == ANY || (this.contrast <= LESS && this.contrast == contrast)
    return sm && cm
  }

  companion object {
    const val ANY = 255
    const val LIGHT = 0
    const val DARK = 1
    const val NO_PREFERENCE = 0
    const val MORE = 1
    const val LESS = 2

    /** The color of an appearance: the last entry matching it. */
    fun pick(entries: List<ColorSetEntry>, scheme: Int, contrast: Int): StyleValue =
      entries.lastOrNull { it.matches(scheme, contrast) }?.color ?: StyleValue.Null
  }
}

// MARK: - Records

/** One style change: a style id (`css_schema::StyleProp`, the `SID` numbers) and its value. */
internal data class StyleRecord(val id: Int, val value: StyleValue)

/** A range of a text's string and the styles of the run it is in ([StyleValue.Runs]). */
internal data class RunSpan(val start: Int, val end: Int, val styles: List<StyleRecord>)

/** What [readRecords] read: the records before the batch stopped being readable, and why it stopped. */
internal data class ReadRecords(val records: List<StyleRecord>, val error: ReadError?)

/**
 * The style id at the head of a record, as the engine writes it: a little-endian `u16`. The only place that knows the id's framing.
 */
internal fun readStyleId(c: ByteCursor): Int = c.u16()

/**
 * The records of a batch `[style id][value]…`, in order. A batch that stops being readable (a value
 * cut short, a tag this reader doesn't know) gives the records before that point and the error.
 */
internal fun readRecords(bytes: ByteBuffer): ReadRecords {
  val c = ByteCursor(bytes)
  val out = ArrayList<StyleRecord>()
  while (c.remaining > 0) {
    try {
      val id = readStyleId(c)
      out.add(StyleRecord(id, StyleValueReader.styleValue(c)))
    } catch (e: ReadError) {
      return ReadRecords(out, e)
    }
  }
  return ReadRecords(out, null)
}

/** The reader of one style value and the readers it uses. */
internal object StyleValueReader {
  fun styleValue(c: ByteCursor): StyleValue = styleValueWithTag(c.u8(), c)

  /** Advances past a style value whose tag was already read, with the same validation as [styleValueWithTag]. */
  fun skipValue(tag: Int, c: ByteCursor) {
    when (tag) {
      0 -> {}
      1, 2, 4, 9 -> c.skip(4)
      3, 5, 6 -> c.skip(2)
      10 -> c.skip(8)
      13 -> c.skip(16)
      else -> styleValueWithTag(tag, c)
    }
  }

  fun styleValueWithTag(tag: Int, c: ByteCursor): StyleValue {
    when (tag) {
      0 -> return StyleValue.Null
      1 -> return StyleValue.Number(c.f32())
      2 -> return StyleValue.IntValue(c.u32().toInt())
      3 -> return StyleValue.Keyword(c.u16())
      4 -> return StyleValue.Rgba(c.u8(), c.u8(), c.u8(), c.u8())
      5 -> return StyleValue.ColorRole(c.u16())
      6 -> return StyleValue.TextStyle(c.u16())
      7 -> {
        // More functions than 4, or an op this reader doesn't know, is unknown; a count whose
        // functions (9 bytes each) can't fit is short.
        val count = c.u8()
        if (count * 9 > c.remaining) throw ReadError.Truncated
        val fns = ArrayList<TransformFunction>()
        var known = count <= 4
        repeat(count) {
          val op = c.u8()
          val x = c.f32()
          val y = c.f32()
          val k = TransformFunction.Kind.fromCode(op)
          if (k != null && known) fns.add(TransformFunction(k, x, y)) else known = false
        }
        if (!known) throw ReadError.UnknownTag(tag)
        return StyleValue.Transform(fns)
      }
      8 -> return colorSet(c)
      9 -> return StyleValue.Em(c.f32())
      10 -> {
        val a = c.f32()
        return StyleValue.Pair(a, c.f32())
      }
      11 -> {
        // A shadow takes at least 20 bytes (four f32, the inset bool, a tag and a role code).
        val count = c.u8()
        if (count * 20 > c.remaining) throw ReadError.Truncated
        val shadows = ArrayList<Shadow>(count)
        repeat(count) {
          val x = c.f32()
          val y = c.f32()
          val blur = c.f32()
          val spread = c.f32()
          val inset = c.bool()
          shadows.add(Shadow(x, y, blur, spread, inset, colorValue(c)))
        }
        return StyleValue.Shadows(shadows)
      }
      12 -> {
        // A family takes at least 2 bytes. More than 8, or a kind other than generic or named, is
        // unknown.
        val count = c.u8()
        if (count * 2 > c.remaining) throw ReadError.Truncated
        val families = ArrayList<FontFamily>()
        repeat(count) {
          when (c.u8()) {
            0 -> families.add(FontFamily.Generic(c.u8()))
            1 -> families.add(FontFamily.Named(c.string()))
            else -> throw ReadError.UnknownTag(tag)
          }
        }
        if (count > WireLimits.MAX_FAMILIES) throw ReadError.UnknownTag(tag)
        return StyleValue.Families(families)
      }
      13, 14, 15 -> return color(tag, c, depth = 1)
      16 -> {
        // A layer takes at least 35 bytes: its kind, tile, spacing, six codes and an index.
        val count = count8(c, minItemSize = 35)
        val layers = ArrayList<Layer>(count)
        repeat(count) { layers.add(layer(c)) }
        return StyleValue.Layers(layers)
      }
      17 -> {
        // A function takes at least 5 bytes; an op this reader doesn't know is unknown.
        val count = count8(c, minItemSize = 5)
        val fns = ArrayList<Transform3Function>(count)
        repeat(count) {
          val op = CssTransform3Op.fromCode(c.u8()) ?: throw ReadError.UnknownTag(tag)
          val args = ArrayList<Float>()
          repeat(Transform3Function.arity(op)) { args.add(c.f32()) }
          fns.add(Transform3Function(op, args))
        }
        return StyleValue.Transform3(fns)
      }
      18 -> {
        val count = count8(c, minItemSize = 4)
        val values = ArrayList<Float>(count)
        repeat(count) { values.add(c.f32()) }
        return StyleValue.Numbers(values)
      }
      19 -> {
        // A rule other than 0 or 1, more commands than `MAX_PATH_COMMANDS`, or a command this
        // reader doesn't know is unknown; a command takes at least a byte.
        val evenOdd = when (c.u8()) {
          0 -> false
          1 -> true
          else -> throw ReadError.UnknownTag(tag)
        }
        val count = c.u16()
        if (count > c.remaining) throw ReadError.Truncated
        if (count > WireLimits.MAX_PATH_COMMANDS) throw ReadError.UnknownTag(tag)
        val commands = ArrayList<PathCommand>(count)
        repeat(count) {
          when (c.u8()) {
            0 -> {
              val x = c.f32()
              commands.add(PathCommand.Move(x, c.f32()))
            }
            1 -> {
              val x = c.f32()
              commands.add(PathCommand.Line(x, c.f32()))
            }
            2 -> {
              val x1 = c.f32()
              val y1 = c.f32()
              val x2 = c.f32()
              val y2 = c.f32()
              val x = c.f32()
              commands.add(PathCommand.Cubic(x1, y1, x2, y2, x, c.f32()))
            }
            3 -> commands.add(PathCommand.Close)
            else -> throw ReadError.UnknownTag(tag)
          }
        }
        return StyleValue.Path(PathValue(evenOdd, commands))
      }
      20 -> {
        val count = count8(c, minItemSize = 8)
        val tags = ArrayList<TagValue>(count)
        repeat(count) {
          val t = listOf(c.u8(), c.u8(), c.u8(), c.u8())
          tags.add(TagValue(t, c.f32()))
        }
        return StyleValue.TagValues(tags)
      }
      21 -> {
        val count = count8(c, minItemSize = 5)
        val lengths = ArrayList<LengthValue>(count)
        repeat(count) {
          val kind = c.u8()
          val v = c.f32()
          when (CssLengthKind.fromCode(kind)) {
            CssLengthKind.PT -> lengths.add(LengthValue.Pt(v))
            CssLengthKind.PERCENT -> lengths.add(LengthValue.Percent(v))
            null -> throw ReadError.UnknownTag(tag)
          }
        }
        return StyleValue.Lengths(lengths)
      }
      22 -> {
        // A function takes at least 3 bytes: an op and a material with no tint.
        val count = count8(c, minItemSize = 3)
        val filters = ArrayList<Filter>(count)
        repeat(count) { filters.add(filter(c)) }
        return StyleValue.Filters(filters)
      }
      23 -> {
        // A record takes at least 3 bytes: a style code and a tag.
        val count = count8(c, minItemSize = 3)
        val records = ArrayList<StyleRecord>(count)
        repeat(count) {
          val id = c.u16()
          val value = styleValue(c)
          if (value is StyleValue.Records) throw ReadError.UnknownTag(tag)
          records.add(StyleRecord(id, value))
        }
        return StyleValue.Records(records)
      }
      24 -> {
        val flags = c.u8()
        val droppedCount = count8(c, minItemSize = 2)
        val dropped = ArrayList<Int>(droppedCount)
        repeat(droppedCount) { dropped.add(c.u16()) }
        // A span takes at least 9 bytes: its range and a count.
        val spanCount = c.u16()
        if (spanCount * 9 > c.remaining) throw ReadError.Truncated
        val spans = ArrayList<RunSpan>(spanCount)
        repeat(spanCount) {
          val start = c.u32().toInt()
          val end = c.u32().toInt()
          val count = count8(c, minItemSize = 3)
          val styles = ArrayList<StyleRecord>(count)
          repeat(count) {
            val id = c.u16()
            val value = styleValue(c)
            if (value is StyleValue.Records || value is StyleValue.Runs) throw ReadError.UnknownTag(tag)
            styles.add(StyleRecord(id, value))
          }
          spans.add(RunSpan(start, end, styles))
        }
        return StyleValue.Runs(flags, dropped, spans)
      }
      else -> throw ReadError.UnknownTag(tag)
    }
  }

  /** A `u8` count of items of at least `minItemSize` bytes each, checked against the bytes left. */
  private fun count8(c: ByteCursor, minItemSize: Int): Int {
    val count = c.u8()
    if (count * minItemSize > c.remaining) throw ReadError.Truncated
    return count
  }

  /** A color (tags 4, 5, 13, 14, 15) whose tag was read; `depth` 1 is the outermost. */
  fun color(tag: Int, c: ByteCursor, depth: Int): StyleValue {
    if ((tag == 14 || tag == 15) && depth >= WireLimits.MAX_COLOR_DEPTH) throw ReadError.UnknownTag(tag)
    when (tag) {
      4 -> return StyleValue.Rgba(c.u8(), c.u8(), c.u8(), c.u8())
      5 -> return StyleValue.ColorRole(c.u16())
      13 -> return StyleValue.P3(c.f32(), c.f32(), c.f32(), c.f32())
      14 -> {
        val space = c.u8()
        val hue = c.u8()
        val share = c.f32()
        val alpha = c.f32()
        val a = color(c, depth + 1)
        val b = color(c, depth + 1)
        return StyleValue.Mix(ColorMix(space, hue, share, alpha, a, b))
      }
      15 -> {
        val model = c.u8()
        val origin = color(c, depth + 1)
        val channels = ArrayList<List<ChannelInstruction>>(4)
        repeat(4) {
          val len = count8(c, minItemSize = 1)
          val program = ArrayList<ChannelInstruction>(len)
          repeat(len) {
            when (val code = c.u8()) {
              0 -> program.add(ChannelInstruction.Channel(c.u8()))
              1 -> program.add(ChannelInstruction.Number(c.f32()))
              else -> {
                val op = CssChannelOp.fromCode(code) ?: throw ReadError.UnknownTag(tag)
                program.add(ChannelInstruction.Apply(op))
              }
            }
          }
          channels.add(program)
        }
        return StyleValue.From(ColorFrom(model, origin, channels))
      }
      else -> throw ReadError.UnknownTag(tag)
    }
  }

  /** A color with its tag. */
  fun color(c: ByteCursor, depth: Int): StyleValue {
    val tag = c.u8()
    return color(tag, c, depth)
  }

  /** A color or a color per appearance (tags 4, 5, 8, 13, 14, 15): of a shadow, a stop, a filter. */
  fun colorValue(c: ByteCursor): StyleValue {
    val tag = c.u8()
    return if (tag == 8) colorSet(c) else color(tag, c, depth = 1)
  }

  /** One layer of `Layers`: a kind this reader doesn't know is unknown. */
  private fun layer(c: ByteCursor): Layer {
    val kind = c.u8()
    val tile = Frame(c.f32(), c.f32(), c.f32(), c.f32())
    val spacingX = c.f32()
    val spacingY = c.f32()
    val repeatX = c.u8()
    val repeatY = c.u8()
    val clip = c.u8()
    val blend = c.u8()
    val mode = c.u8()
    val composite = c.u8()
    val image = when (CssLayerKind.fromCode(kind and 0x7F)) {
      CssLayerKind.LINEAR -> LayerImage.Linear(c.f32(), c.f32(), c.f32(), c.f32())
      CssLayerKind.RADIAL -> LayerImage.Radial(c.f32(), c.f32(), c.f32(), c.f32())
      CssLayerKind.CONIC -> LayerImage.Conic(c.f32(), c.f32(), c.f32())
      CssLayerKind.IMAGE -> LayerImage.Image(c.u32())
      null -> throw ReadError.UnknownTag(16)
    }
    val l = Layer(
      image = image, repeating = (kind and 0x80) != 0, tile = tile, spacingX = spacingX, spacingY = spacingY,
      repeatX = repeatX, repeatY = repeatY, clip = clip, blend = blend, mode = mode, composite = composite,
    )
    if (image is LayerImage.Image) return l
    val space = c.u8()
    val hue = c.u8()
    // A stop takes at least 7 bytes: its position, a tag and a role code.
    val count = c.u16()
    if (count * 7 > c.remaining) throw ReadError.Truncated
    val stops = ArrayList<GradientStop>(count)
    repeat(count) {
      val position = c.f32()
      stops.add(GradientStop(position, colorValue(c)))
    }
    return l.copy(space = space, hue = hue, stops = stops)
  }

  /** One function of `Filters`: an op this reader doesn't know is unknown (after its number). */
  private fun filter(c: ByteCursor): Filter {
    when (val code = c.u8()) {
      CssFilterOp.DROP_SHADOW.code -> {
        val x = c.f32()
        val y = c.f32()
        val blur = c.f32()
        return Filter.DropShadow(x, y, blur, colorValue(c))
      }
      CssFilterOp.MATERIAL.code -> {
        val material = c.u8()
        return Filter.Material(material, if (c.bool()) colorValue(c) else null)
      }
      else -> {
        val v = c.f32()
        val op = CssFilterOp.fromCode(code) ?: throw ReadError.UnknownTag(22)
        return Filter.Amount(op, v)
      }
    }
  }

  /**
   * A `ColorSet` after its tag. An entry takes at least 5 bytes. More entries than 6, a color tag
   * that isn't a color (another set included), or a first entry that isn't any / any is unknown.
   */
  fun colorSet(c: ByteCursor): StyleValue {
    val tag = 8
    val count = c.u8()
    if (count * 5 > c.remaining) throw ReadError.Truncated
    val entries = ArrayList<ColorSetEntry>()
    repeat(count) {
      val scheme = c.u8()
      val contrast = c.u8()
      entries.add(ColorSetEntry(scheme, contrast, color(c, depth = 1)))
    }
    val first = entries.firstOrNull()
    if (count > 6 || first == null || first.scheme != ColorSetEntry.ANY || first.contrast != ColorSetEntry.ANY) {
      throw ReadError.UnknownTag(tag)
    }
    return StyleValue.ColorSet(entries)
  }
}
