// The Kotlin side of ios/Paint/Tests/TestEncoder.swift: the encoder of style values, for reader
// tests. The golden vectors written by Rust are the real oracle
// (`WireValuesTests.goldenStyleRecordsReadWhole`); this only builds cases by hand. Test-only.

package com.margelo.nitro.css.paint

internal class Bytes {
  private val out = java.io.ByteArrayOutputStream()

  val b: ByteArray get() = out.toByteArray()

  fun u8(v: Int) {
    out.write(v and 0xFF)
  }

  fun u16(v: Int) {
    u8(v)
    u8(v ushr 8)
  }

  fun u32(v: Long) {
    for (shift in 0 until 32 step 8) u8((v ushr shift).toInt())
  }

  fun f32(v: Float) {
    u32(v.toRawBits().toLong() and 0xFFFF_FFFFL)
  }

  fun str(s: String) {
    val utf8 = s.toByteArray(Charsets.UTF_8)
    u32(utf8.size.toLong())
    out.write(utf8)
  }

  fun raw(bytes: List<Int>) {
    for (x in bytes) u8(x)
  }

  /** One record of a batch: the style id as `readStyleId` reads it, then the value. */
  fun record(id: Int, v: StyleValue) {
    u16(id)
    styleValue(v)
  }

  fun styleValue(v: StyleValue) {
    when (v) {
      StyleValue.Null -> u8(0)
      is StyleValue.Number -> { u8(1); f32(v.value) }
      is StyleValue.IntValue -> { u8(2); u32(v.value.toLong() and 0xFFFF_FFFFL) }
      is StyleValue.Keyword -> { u8(3); u16(v.code) }
      is StyleValue.Rgba -> { u8(4); raw(listOf(v.r, v.g, v.b, v.a)) }
      is StyleValue.ColorRole -> { u8(5); u16(v.code) }
      is StyleValue.TextStyle -> { u8(6); u16(v.code) }
      is StyleValue.Transform -> {
        u8(7); u8(v.functions.size)
        for (f in v.functions) { u8(f.kind.code); f32(f.a); f32(f.b) }
      }
      is StyleValue.ColorSet -> {
        u8(8); u8(v.entries.size)
        for (e in v.entries) { u8(e.scheme); u8(e.contrast); styleValue(e.color) }
      }
      is StyleValue.Em -> { u8(9); f32(v.value) }
      is StyleValue.Pair -> { u8(10); f32(v.first); f32(v.second) }
      is StyleValue.Shadows -> {
        u8(11); u8(v.shadows.size)
        for (s in v.shadows) {
          f32(s.x); f32(s.y); f32(s.blur); f32(s.spread); u8(if (s.inset) 1 else 0); styleValue(s.color)
        }
      }
      is StyleValue.Families -> {
        u8(12); u8(v.families.size)
        for (f in v.families) {
          when (f) {
            is FontFamily.Generic -> { u8(0); u8(f.code) }
            is FontFamily.Named -> { u8(1); str(f.name) }
          }
        }
      }
      is StyleValue.P3 -> { u8(13); for (x in listOf(v.r, v.g, v.b, v.a)) f32(x) }
      is StyleValue.Mix -> {
        val m = v.mix
        u8(14); u8(m.space); u8(m.hue); f32(m.share); f32(m.alpha); styleValue(m.a); styleValue(m.b)
      }
      is StyleValue.From -> {
        val f = v.from
        u8(15); u8(f.model); styleValue(f.origin)
        for (program in f.channels) {
          u8(program.size)
          for (op in program) {
            when (op) {
              is ChannelInstruction.Channel -> { u8(0); u8(op.index) }
              is ChannelInstruction.Number -> { u8(1); f32(op.value) }
              is ChannelInstruction.Apply -> u8(op.op.code)
            }
          }
        }
      }
      is StyleValue.Layers -> {
        u8(16); u8(v.layers.size)
        for (l in v.layers) layer(l)
      }
      is StyleValue.Transform3 -> {
        u8(17); u8(v.functions.size)
        for (fn in v.functions) { u8(fn.op.code); fn.args.forEach { f32(it) } }
      }
      is StyleValue.Numbers -> { u8(18); u8(v.values.size); v.values.forEach { f32(it) } }
      is StyleValue.Path -> {
        val p = v.path
        u8(19); u8(if (p.evenOdd) 1 else 0); u16(p.commands.size)
        for (c in p.commands) {
          when (c) {
            is PathCommand.Move -> { u8(0); f32(c.x); f32(c.y) }
            is PathCommand.Line -> { u8(1); f32(c.x); f32(c.y) }
            is PathCommand.Cubic -> { u8(2); for (x in listOf(c.x1, c.y1, c.x2, c.y2, c.x, c.y)) f32(x) }
            PathCommand.Close -> u8(3)
          }
        }
      }
      is StyleValue.TagValues -> { u8(20); u8(v.tags.size); for (t in v.tags) { raw(t.tag); f32(t.value) } }
      is StyleValue.Lengths -> {
        u8(21); u8(v.lengths.size)
        for (l in v.lengths) {
          when (l) {
            is LengthValue.Pt -> { u8(0); f32(l.value) }
            is LengthValue.Percent -> { u8(1); f32(l.value) }
          }
        }
      }
      is StyleValue.Filters -> {
        u8(22); u8(v.filters.size)
        for (f in v.filters) {
          when (f) {
            is Filter.Amount -> { u8(f.op.code); f32(f.value) }
            is Filter.DropShadow -> { u8(3); f32(f.x); f32(f.y); f32(f.blur); styleValue(f.color) }
            is Filter.Material -> {
              u8(10); u8(f.material); u8(if (f.tint == null) 0 else 1)
              f.tint?.let { styleValue(it) }
            }
          }
        }
      }
      is StyleValue.Records -> {
        u8(23); u8(v.records.size)
        for (r in v.records) { u16(r.id); styleValue(r.value) }
      }
      is StyleValue.Runs -> {
        u8(24); u8(v.flags); u8(v.dropped.size)
        for (d in v.dropped) u16(d)
        u16(v.spans.size)
        for (s in v.spans) {
          u32(s.start.toLong()); u32(s.end.toLong()); u8(s.styles.size)
          for (r in s.styles) { u16(r.id); styleValue(r.value) }
        }
      }
    }
  }

  fun layer(l: Layer) {
    val kind = when (l.image) {
      is LayerImage.Linear -> 0
      is LayerImage.Radial -> 1
      is LayerImage.Conic -> 2
      is LayerImage.Image -> 3
    }
    u8(kind or (if (l.repeating) 0x80 else 0))
    for (v in listOf(l.tile.x, l.tile.y, l.tile.width, l.tile.height, l.spacingX, l.spacingY)) f32(v)
    raw(listOf(l.repeatX, l.repeatY, l.clip, l.blend, l.mode, l.composite))
    when (val i = l.image) {
      is LayerImage.Linear -> for (v in listOf(i.x1, i.y1, i.x2, i.y2)) f32(v)
      is LayerImage.Radial -> for (v in listOf(i.cx, i.cy, i.rx, i.ry)) f32(v)
      is LayerImage.Conic -> for (v in listOf(i.cx, i.cy, i.from)) f32(v)
      is LayerImage.Image -> { u32(i.index); return }
    }
    u8(l.space); u8(l.hue); u16(l.stops.size)
    for (stop in l.stops) { f32(stop.position); styleValue(stop.color) }
  }
}
