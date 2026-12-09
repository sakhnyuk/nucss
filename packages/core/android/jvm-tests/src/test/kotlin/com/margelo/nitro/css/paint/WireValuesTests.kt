// The style value reader and the record framing (WireValues.kt): every tag round-trips, a batch
// reads in order and stops where it can't go on, and every style record of the vectors Rust writes
// (crates/css-paint/tests/vectors, by `write_style_value`) reads whole.
//
// The same tests as ios/Paint/Tests/WireValuesTests.swift.

package com.margelo.nitro.css.paint

import java.io.File
import java.nio.ByteBuffer
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

private fun read(bytes: ByteArray): ReadRecords = readRecords(ByteBuffer.wrap(bytes))

private fun bytesOf(vararg xs: Int): ByteArray = ByteArray(xs.size) { xs[it].toByte() }

private val everyValue: List<StyleValue> = listOf(
  StyleValue.Null, StyleValue.Number(0.5f), StyleValue.IntValue(3), StyleValue.Keyword(4),
  StyleValue.Rgba(0x12, 0xAB, 0, 0xFF), StyleValue.ColorRole(0), StyleValue.TextStyle(6),
  StyleValue.Transform(
    listOf(
      TransformFunction(TransformFunction.Kind.TRANSLATE, 0f, 4f),
      TransformFunction(TransformFunction.Kind.SCALE, 1.5f, 1.5f),
      TransformFunction(TransformFunction.Kind.ROTATE, -90f),
    ),
  ),
  StyleValue.ColorSet(
    listOf(
      ColorSetEntry(scheme = 255, contrast = 255, color = StyleValue.Rgba(0, 0, 0, 0x33)),
      ColorSetEntry(scheme = 1, contrast = 255, color = StyleValue.ColorRole(0)),
    ),
  ),
  StyleValue.Em(1.25f), StyleValue.Pair(50f, 30f),
  StyleValue.Shadows(
    listOf(
      Shadow(x = 0f, y = 1f, blur = 2f, spread = -0.5f, inset = false, color = StyleValue.Rgba(0, 0, 0, 255)),
      Shadow(x = 0f, y = 1f, blur = 3f, spread = 0f, inset = true, color = StyleValue.ColorRole(7)),
    ),
  ),
  StyleValue.Families(listOf(FontFamily.Named("Avenir Next"), FontFamily.Generic(3))),
  StyleValue.P3(0f, 0.48f, 1f, 1f),
  StyleValue.Mix(
    ColorMix(space = 2, hue = 0, share = 0.2f, alpha = 1f, a = StyleValue.ColorRole(6), b = StyleValue.Rgba(255, 255, 255, 255)),
  ),
  StyleValue.From(
    ColorFrom(
      model = 0, origin = StyleValue.ColorRole(0),
      channels = listOf(
        listOf(ChannelInstruction.Channel(0)), listOf(ChannelInstruction.Channel(1)), listOf(ChannelInstruction.Channel(2)),
        listOf(ChannelInstruction.Channel(3), ChannelInstruction.Number(0.5f), ChannelInstruction.Apply(CssChannelOp.MUL)),
      ),
    ),
  ),
  StyleValue.Layers(
    listOf(
      Layer(
        image = LayerImage.Linear(0f, 0f, 0f, 100f), tile = Frame(0f, 0f, 200f, 100f), space = 2,
        stops = listOf(GradientStop(0f, StyleValue.ColorRole(20)), GradientStop(1f, StyleValue.Rgba(0, 0, 0, 0))),
      ),
      Layer(image = LayerImage.Image(3), repeating = false, tile = Frame(0f, 0f, 10f, 10f), repeatX = 1),
    ),
  ),
  StyleValue.Transform3(
    listOf(
      Transform3Function(CssTransform3Op.PERSPECTIVE, listOf(800f)),
      Transform3Function(CssTransform3Op.ROTATE, listOf(0f, 1f, 0f, 180f)),
      Transform3Function(CssTransform3Op.TRANSLATE, listOf(10f, 0f, -20f)),
    ),
  ),
  StyleValue.Numbers(listOf(0f, 0f, -10f)),
  StyleValue.Path(
    PathValue(
      evenOdd = true,
      commands = listOf(
        PathCommand.Move(0f, 0f), PathCommand.Line(10f, 0f), PathCommand.Cubic(1f, 2f, 3f, 4f, 5f, 6f), PathCommand.Close,
      ),
    ),
  ),
  StyleValue.TagValues(listOf(TagValue("liga".toByteArray(Charsets.UTF_8).map { it.toInt() and 0xFF }, 0f))),
  StyleValue.Lengths(listOf(LengthValue.Pt(4f), LengthValue.Percent(50f))),
  StyleValue.Filters(
    listOf(
      Filter.Amount(CssFilterOp.GRAYSCALE, 1f), Filter.DropShadow(0f, 2f, 6f, StyleValue.Rgba(0, 0, 0, 0x4D)),
      Filter.Material(5, tint = StyleValue.ColorRole(20)), Filter.Material(2, tint = null),
    ),
  ),
)

class WireValuesTests {
  @Test
  fun everyStyleValueTagRoundTrips() {
    val b = Bytes()
    everyValue.forEachIndexed { i, v -> b.record(i + 38, v) }
    val out = read(b.b)
    assertNull(out.error)
    assertEquals(everyValue.mapIndexed { i, v -> StyleRecord(i + 38, v) }, out.records)
  }

  @Test
  fun theStyleIdIsALittleEndianU16() {
    val c = try {
      readStyleId(ByteCursor(ByteBuffer.wrap(bytesOf(0x2A, 0x01))))
    } catch (_: ReadError) {
      null
    }
    assertEquals(0x012A, c)
    assertEquals(ReadError.Truncated, read(bytesOf(0x27)).error, "half an id")
  }

  @Test
  fun aBatchStopsWhereItCantGoOn() = expecting {
    val b = Bytes()
    b.record(39, StyleValue.ColorRole(8))
    b.record(40, StyleValue.Number(0.5f))
    b.u16(41)
    b.u8(99) // a tag this reader doesn't know
    b.record(42, StyleValue.Number(1f))
    val out = read(b.b)
    that(out.records == listOf(StyleRecord(39, StyleValue.ColorRole(8)), StyleRecord(40, StyleValue.Number(0.5f)))) {
      "records ${out.records}"
    }
    that(out.error == ReadError.UnknownTag(99)) { "error ${out.error}" }
    // A value cut short.
    val t = Bytes()
    t.record(39, StyleValue.ColorRole(8))
    t.u16(40)
    t.u8(1)
    t.raw(listOf(0, 0))
    that(read(t.b).records.size == 1) { "cut short: ${read(t.b).records}" }
    that(read(t.b).error == ReadError.Truncated) { "cut short: ${read(t.b).error}" }
    that(read(ByteArray(0)).records.isEmpty() && read(ByteArray(0)).error == null) { "empty" }
  }

  @Test
  fun unknownCodesInsideAValueStopTheBatch() = expecting {
    // Five functions of tag 7 (at most 4), a family of kind 2, a color set without any / any first.
    val cases: List<List<Int>> = listOf(
      listOf(7, 5) + List(45) { 0 },
      listOf(12, 1, 2, 0),
      listOf(8, 1, 0, 255, 5, 0, 0),
    )
    for (value in cases) {
      val bytes = (listOf(38, 0) + value).map { it.toByte() }.toByteArray()
      that(read(bytes).error != null) { "$value" }
    }
  }

  /** Every truncation of a batch either reads or stops with an error; the reader never throws anything else. */
  @Test
  fun truncationsAndFlipsNeverCrash() {
    val b = Bytes()
    everyValue.forEachIndexed { i, v -> b.record(i, v) }
    val all = b.b
    for (n in 0 until all.size) read(all.copyOf(n))
    for (i in 0 until all.size step 3) {
      for (v in listOf(0x00, 0x01, 0x7F, 0x80, 0xFF)) {
        val m = all.copyOf()
        m[i] = v.toByte()
        read(m)
      }
    }
  }

  // MARK: - The style vectors Rust writes

  /** A line of `style-values.txt`: its kind (`value` or `reject`), the record's bytes, the rest of the line. */
  private class VectorLine(val kind: String, val record: ByteArray, val text: String)

  private fun vectorLines(): List<VectorLine> {
    val file = File(styleVectorsDir, "style-values.txt")
    return file.readText(Charsets.UTF_8).split("\n").filter { it.isNotEmpty() }.map { line ->
      val parts = line.split(" ", limit = 3)
      val hex = parts[1]
      val bytes = ByteArray(hex.length / 2) { hex.substring(2 * it, 2 * it + 2).toInt(16).toByte() }
      VectorLine(parts[0], bytes, parts.getOrElse(2) { "" })
    }
  }

  /**
   * `crates/css-paint/tests/vectors/style-values.txt`, which Rust's `write_style_value` writes (its
   * test `the_committed_style_vectors_are_what_the_code_produces`): every `value` record reads whole
   * as one value, and the values carry every tag; every `reject` record (an unknown tag, or an
   * unknown code inside a value, or a color nested past the limit) stops the reader with `UnknownTag`.
   */
  @Test
  fun styleVectorRecordsReadAsRustWroteThem() = expecting {
    val lines = vectorLines()
    val values = lines.filter { it.kind == "value" }
    val rejects = lines.filter { it.kind == "reject" }
    that(values.size > 100 && rejects.size >= 15) { "${values.size} values, ${rejects.size} rejects" }
    that(lines.all { it.kind == "value" || it.kind == "reject" }) { "an unknown kind of line" }
    val tags = HashSet<Int>()
    for (v in values) {
      if (v.record.size > 2) tags.add(v.record[2].toInt() and 0xFF)
      val c = ByteCursor(ByteBuffer.wrap(v.record))
      try {
        readStyleId(c)
        StyleValueReader.styleValue(c)
        that(c.remaining == 0) { "${v.text}: leaves ${c.remaining} bytes" }
      } catch (e: ReadError) {
        issue("${v.text}: $e")
        continue
      }
      val out = read(v.record)
      that(out.error == null && out.records.size == 1) { "${v.text}: ${out.error}" }
    }
    that(tags == (0..24).toSet()) { "${tags.sorted()}" }
    for (r in rejects) {
      val out = read(r.record)
      that(out.records.isEmpty() && out.error is ReadError.UnknownTag) { "${r.text}: ${out.records} ${out.error}" }
    }
  }

  @Test
  fun styleVectorValuesAsRustWroteThem() {
    // The text of each line is Rust's `Debug` of the value; a few, read here.
    val values = vectorLines().filter { it.kind == "value" }.flatMap { l -> read(l.record).records.map { it.value } }
    assertTrue(values.contains(StyleValue.P3(1f, 0f, 0.25f, 0.5f)))
    assertTrue(values.contains(StyleValue.Rgba(10, 132, 255, 255)), "background-color: #0a84ff")
    assertTrue(values.contains(StyleValue.Em(1.4f)))
    val found = values.any { v ->
      val first = (v as? StyleValue.Shadows)?.shadows?.firstOrNull()?.color as? StyleValue.ColorSet
        ?: return@any false
      val e = first.entries
      e.size == 4 && e[0].color == StyleValue.Rgba(0, 0, 0, 255) && e[1].scheme == 1
    }
    assertTrue(found)
  }

  @Test
  fun directionRecordRoundTrips() {
    val w = Bytes()
    w.record(SID.DIRECTION, StyleValue.Keyword(CssDirection.RTL.code))
    w.record(SID.DIRECTION, StyleValue.Keyword(CssDirection.LTR.code))
    w.record(SID.DIRECTION, StyleValue.Null)
    val out = read(w.b)
    assertNull(out.error)
    assertEquals(
      listOf(
        StyleRecord(196, StyleValue.Keyword(1)),
        StyleRecord(196, StyleValue.Keyword(0)),
        StyleRecord(196, StyleValue.Null),
      ),
      out.records,
    )
  }

  @Test
  fun cursorResetHandlesLittleAndBigEndianWithoutCorruptingPosition() {
    val w = Bytes()
    w.record(SID.BACKGROUND_COLOR, StyleValue.Rgba(10, 20, 30, 255))
    w.record(SID.FONT_SIZE, StyleValue.Number(16.5f))
    val leBuf = ByteBuffer.wrap(w.b).order(java.nio.ByteOrder.LITTLE_ENDIAN)
    val beBuf = ByteBuffer.wrap(w.b).order(java.nio.ByteOrder.BIG_ENDIAN)
    val cursor = ByteCursor(leBuf)
    assertEquals(SID.BACKGROUND_COLOR, cursor.u16())
    assertEquals(StyleValue.Rgba(10, 20, 30, 255), StyleValueReader.styleValue(cursor))
    assertEquals(SID.FONT_SIZE, cursor.u16())
    assertEquals(StyleValue.Number(16.5f), StyleValueReader.styleValue(cursor))
    assertEquals(0, cursor.remaining)
    assertEquals(0, leBuf.position())

    cursor.reset(beBuf)
    assertEquals(SID.BACKGROUND_COLOR, cursor.u16())
    assertEquals(StyleValue.Rgba(10, 20, 30, 255), StyleValueReader.styleValue(cursor))
    assertEquals(SID.FONT_SIZE, cursor.u16())
    assertEquals(StyleValue.Number(16.5f), StyleValueReader.styleValue(cursor))
    assertEquals(0, cursor.remaining)
    assertEquals(0, beBuf.position())
  }

  @Test
  fun skipValueMatchesStyleValueForEveryRustVector() = expecting {
    val lines = vectorLines()
    val cursor = ByteCursor(ByteBuffer.allocate(0))
    for (v in lines.filter { it.kind == "value" }) {
      val buf = ByteBuffer.wrap(v.record).order(java.nio.ByteOrder.LITTLE_ENDIAN)
      cursor.reset(buf)
      try {
        cursor.u16()
        val tag = cursor.u8()
        StyleValueReader.skipValue(tag, cursor)
        that(cursor.remaining == 0) { "${v.text}: skipValue left ${cursor.remaining} bytes" }
      } catch (e: ReadError) {
        issue("${v.text}: skipValue threw $e")
      }
    }
    for (r in lines.filter { it.kind == "reject" }) {
      val buf = ByteBuffer.wrap(r.record).order(java.nio.ByteOrder.LITTLE_ENDIAN)
      cursor.reset(buf)
      var threw = false
      try {
        cursor.u16()
        val tag = cursor.u8()
        StyleValueReader.skipValue(tag, cursor)
      } catch (e: ReadError.UnknownTag) {
        threw = true
      } catch (e: ReadError) {
        issue("${r.text}: skipValue threw $e instead of UnknownTag")
        continue
      }
      that(threw) { "${r.text}: skipValue did not reject" }
    }
  }

  @Test
  fun cursorResetSlicesPackedBatchWithoutMutatingBuffer() {
    val first = Bytes().apply { record(SID.BACKGROUND_COLOR, StyleValue.Rgba(1, 2, 3, 255)) }.b
    val second = Bytes().apply { record(SID.OPACITY, StyleValue.Number(0.5f)) }.b
    val total = (12 + first.size) + 12 + (12 + second.size)
    val batch = ByteBuffer.allocateDirect(total + 32).order(java.nio.ByteOrder.LITTLE_ENDIAN)
    batch.putLong(0x1111L)
    batch.putInt(first.size)
    batch.put(first)
    // Resized entry (len == 0).
    batch.putLong(0x2222L)
    batch.putInt(0)
    batch.putLong(0x3333L)
    batch.putInt(second.size)
    batch.put(second)
    batch.position(0)

    val cursor = ByteCursor(batch, 0, 0)
    var pos = 0
    val seen = ArrayList<Pair<Long, StyleRecord?>>()
    for (i in 0 until 3) {
      val node = batch.getLong(pos)
      val len = batch.getInt(pos + 8)
      val payloadOffset = pos + 12
      pos = payloadOffset + len
      if (len == 0) {
        seen.add(node to null)
      } else {
        cursor.reset(batch, payloadOffset, len)
        val id = cursor.u16()
        val value = StyleValueReader.styleValue(cursor)
        assertEquals(0, cursor.remaining)
        seen.add(node to StyleRecord(id, value))
      }
    }
    assertEquals(total, pos)
    assertEquals(0, batch.position())
    assertEquals(
      listOf(
        0x1111L to StyleRecord(SID.BACKGROUND_COLOR, StyleValue.Rgba(1, 2, 3, 255)),
        0x2222L to null,
        0x3333L to StyleRecord(SID.OPACITY, StyleValue.Number(0.5f)),
      ),
      seen,
    )
  }
}
