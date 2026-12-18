// The encoder of style values, for reader tests. The golden vectors written by Rust are the real
// oracle (`WireValuesTests.goldenStyleRecordsReadWhole`); this only builds cases by hand.
//
// Not part of the module: compiled only with `-D CSS_PAINT_TESTS` (SwiftPM compiles every file under
// ios/, so the whole file is behind the flag).

#if CSS_PAINT_TESTS
@testable import NitroCss

typealias StyleValue = CssPaint.StyleValue

struct Bytes {
    var b: [UInt8] = []

    mutating func u8(_ v: UInt8) { b.append(v) }
    mutating func u16(_ v: UInt16) { withUnsafeBytes(of: v.littleEndian) { b.append(contentsOf: $0) } }
    mutating func u32(_ v: UInt32) { withUnsafeBytes(of: v.littleEndian) { b.append(contentsOf: $0) } }
    mutating func f32(_ v: Float) { u32(v.bitPattern) }
    mutating func str(_ s: String) {
        u32(UInt32(s.utf8.count))
        b.append(contentsOf: s.utf8)
    }
    mutating func raw(_ bytes: [UInt8]) { b.append(contentsOf: bytes) }

    /// One record of a batch: the style id as `CssPaint.readStyleId` reads it, then the value.
    mutating func record(_ id: UInt16, _ v: StyleValue) {
        u16(id)
        styleValue(v)
    }

    mutating func styleValue(_ v: StyleValue) {
        switch v {
        case .null: u8(0)
        case .number(let n): u8(1); f32(n)
        case .int(let i): u8(2); u32(UInt32(bitPattern: i))
        case .keyword(let k): u8(3); u16(k)
        case .rgba(let r, let g, let bb, let a): u8(4); raw([r, g, bb, a])
        case .colorRole(let c): u8(5); u16(c)
        case .textStyle(let t): u8(6); u16(t)
        case .transform(let fns):
            u8(7); u8(UInt8(fns.count))
            for f in fns { u8(f.kind.rawValue); f32(f.a); f32(f.b) }
        case .colorSet(let entries):
            u8(8); u8(UInt8(entries.count))
            for e in entries { u8(e.scheme); u8(e.contrast); styleValue(e.color) }
        case .em(let k): u8(9); f32(k)
        case .pair(let a, let b): u8(10); f32(a); f32(b)
        case .shadows(let shadows):
            u8(11); u8(UInt8(shadows.count))
            for s in shadows {
                f32(s.x); f32(s.y); f32(s.blur); f32(s.spread); u8(s.inset ? 1 : 0); styleValue(s.color)
            }
        case .families(let families):
            u8(12); u8(UInt8(families.count))
            for f in families {
                switch f {
                case .generic(let g): u8(0); u8(g)
                case .named(let n): u8(1); str(n)
                }
            }
        case .p3(let r, let g, let bb, let a): u8(13); for x in [r, g, bb, a] { f32(x) }
        case .mix(let m):
            u8(14); u8(m.space); u8(m.hue); f32(m.share); f32(m.alpha); styleValue(m.a); styleValue(m.b)
        case .from(let f):
            u8(15); u8(f.model); styleValue(f.origin)
            for program in f.channels {
                u8(UInt8(program.count))
                for op in program {
                    switch op {
                    case .channel(let i): u8(0); u8(i)
                    case .number(let v): u8(1); f32(v)
                    case .apply(let fn): u8(fn.rawValue)
                    }
                }
            }
        case .layers(let layers):
            u8(16); u8(UInt8(layers.count))
            for l in layers { layer(l) }
        case .transform3(let fns):
            u8(17); u8(UInt8(fns.count))
            for fn in fns { u8(fn.op.rawValue); fn.args.forEach { f32($0) } }
        case .numbers(let values): u8(18); u8(UInt8(values.count)); values.forEach { f32($0) }
        case .path(let p):
            u8(19); u8(p.evenOdd ? 1 : 0); u16(UInt16(p.commands.count))
            for c in p.commands {
                switch c {
                case .move(let x, let y): u8(0); f32(x); f32(y)
                case .line(let x, let y): u8(1); f32(x); f32(y)
                case .cubic(let x1, let y1, let x2, let y2, let x, let y): u8(2); for v in [x1, y1, x2, y2, x, y] { f32(v) }
                case .close: u8(3)
                }
            }
        case .tagValues(let tags): u8(20); u8(UInt8(tags.count)); for t in tags { raw(t.tag); f32(t.value) }
        case .lengths(let lengths):
            u8(21); u8(UInt8(lengths.count))
            for l in lengths {
                switch l {
                case .pt(let v): u8(0); f32(v)
                case .percent(let v): u8(1); f32(v)
                }
            }
        case .filters(let filters):
            u8(22); u8(UInt8(filters.count))
            for f in filters {
                switch f {
                case .amount(let op, let v): u8(op.rawValue); f32(v)
                case .dropShadow(let x, let y, let blur, let color): u8(3); f32(x); f32(y); f32(blur); styleValue(color)
                case .material(let m, let tint):
                    u8(10); u8(m); u8(tint == nil ? 0 : 1)
                    if let tint { styleValue(tint) }
                }
            }
        case .records(let records):
            u8(23); u8(UInt8(records.count))
            for r in records { u16(r.id); styleValue(r.value) }
        case .runs(let runs):
            u8(24); u8(runs.flags); u8(UInt8(runs.dropped.count))
            for d in runs.dropped { u16(d) }
            u16(UInt16(runs.spans.count))
            for s in runs.spans {
                u32(UInt32(s.start)); u32(UInt32(s.end)); u8(UInt8(s.styles.count))
                for r in s.styles { u16(r.id); styleValue(r.value) }
            }
        }
    }

    mutating func layer(_ l: CssPaint.Layer) {
        let kind: UInt8 = switch l.image { case .linear: 0; case .radial: 1; case .conic: 2; case .image: 3 }
        u8(kind | (l.repeating ? 0x80 : 0))
        for v in [l.tile.x, l.tile.y, l.tile.width, l.tile.height, l.spacingX, l.spacingY] { f32(v) }
        raw([l.repeatX, l.repeatY, l.clip, l.blend, l.mode, l.composite])
        switch l.image {
        case .linear(let x1, let y1, let x2, let y2): for v in [x1, y1, x2, y2] { f32(v) }
        case .radial(let cx, let cy, let rx, let ry): for v in [cx, cy, rx, ry] { f32(v) }
        case .conic(let cx, let cy, let from): for v in [cx, cy, from] { f32(v) }
        case .image(let index): u32(index); return
        }
        u8(l.space); u8(l.hue); u16(UInt16(l.stops.count))
        for stop in l.stops { f32(stop.position); styleValue(stop.color) }
    }
}
#endif
