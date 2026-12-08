// The style value reader and the record framing (WireValues.swift): every tag round-trips, a batch
// reads in order and stops where it can't go on, and every style record of the vectors Rust writes
// (crates/css-paint/tests/vectors, by `write_style_value`) reads whole.
//
// Platform-independent. Compiled only with `-D CSS_PAINT_TESTS`.

#if CSS_PAINT_TESTS
import Foundation
import Testing
@testable import NitroCss

private typealias P = CssPaint

private func read(_ bytes: [UInt8]) -> (records: [P.StyleRecord], error: P.ReadError?) {
    bytes.withUnsafeBytes { P.readRecords($0) }
}

private let everyValue: [StyleValue] = [
    .null, .number(0.5), .int(3), .keyword(4), .rgba(r: 0x12, g: 0xAB, b: 0, a: 0xFF), .colorRole(0), .textStyle(6),
    .transform([P.TransformFunction(.translate, 0, 4), P.TransformFunction(.scale, 1.5, 1.5), P.TransformFunction(.rotate, -90)]),
    .colorSet([P.ColorSetEntry(scheme: 255, contrast: 255, color: .rgba(r: 0, g: 0, b: 0, a: 0x33)),
               P.ColorSetEntry(scheme: 1, contrast: 255, color: .colorRole(0))]),
    .em(1.25), .pair(50, 30),
    .shadows([P.Shadow(x: 0, y: 1, blur: 2, spread: -0.5, inset: false, color: .rgba(r: 0, g: 0, b: 0, a: 255)),
              P.Shadow(x: 0, y: 1, blur: 3, spread: 0, inset: true, color: .colorRole(7))]),
    .families([.named("Avenir Next"), .generic(3)]),
    .p3(r: 0, g: 0.48, b: 1, a: 1),
    .mix(P.ColorMix(space: 2, hue: 0, share: 0.2, alpha: 1, a: .colorRole(6), b: .rgba(r: 255, g: 255, b: 255, a: 255))),
    .from(P.ColorFrom(model: 0, origin: .colorRole(0), channels: [[.channel(0)], [.channel(1)], [.channel(2)],
                                                                    [.channel(3), .number(0.5), .apply(.mul)]])),
    .layers([P.Layer(image: .linear(x1: 0, y1: 0, x2: 0, y2: 100), tile: P.Frame(x: 0, y: 0, width: 200, height: 100),
                     space: 2, stops: [P.GradientStop(position: 0, color: .colorRole(20)),
                                       P.GradientStop(position: 1, color: .rgba(r: 0, g: 0, b: 0, a: 0))]),
             P.Layer(image: .image(index: 3), repeating: false, tile: P.Frame(x: 0, y: 0, width: 10, height: 10), repeatX: 1)]),
    .transform3([P.Transform3Function(.perspective, [800]), P.Transform3Function(.rotate, [0, 1, 0, 180]),
                 P.Transform3Function(.translate, [10, 0, -20])]),
    .numbers([0, 0, -10]),
    .path(P.PathValue(evenOdd: true, commands: [.move(x: 0, y: 0), .line(x: 10, y: 0),
                                                .cubic(x1: 1, y1: 2, x2: 3, y2: 4, x: 5, y: 6), .close])),
    .tagValues([P.TagValue(tag: Array("liga".utf8), value: 0)]),
    .lengths([.pt(4), .percent(50)]),
    .filters([.amount(.grayscale, 1), .dropShadow(x: 0, y: 2, blur: 6, color: .rgba(r: 0, g: 0, b: 0, a: 0x4D)),
              .material(5, tint: .colorRole(20)), .material(2, tint: nil)]),
]

@Test func everyStyleValueTagRoundTrips() {
    var b = Bytes()
    for (i, v) in everyValue.enumerated() { b.record(UInt16(i + 38), v) }
    let out = read(b.b)
    #expect(out.error == nil)
    #expect(out.records == everyValue.enumerated().map { P.StyleRecord(id: UInt16($0.offset + 38), value: $0.element) })
}

/// `isSameColor` answers as the text of the two values does, for every pair: colors of every kind, zero and
/// negative zero, NaNs with different bits, one color written in two ways, and values that are no color.
@Test func colorsAreTheSameWhereTheirTextIs() {
    let floats: [Float] = [0, -0.0, 0.5, 1, .infinity, .nan, Float(bitPattern: 0x7FC0_0001), Float(bitPattern: 0xFFC0_0000),
                           .signalingNaN]
    var values: [StyleValue] = everyValue
    let red = StyleValue.rgba(r: 255, g: 0, b: 0, a: 255)
    values += [red, .rgba(r: 255, g: 0, b: 0, a: 254), .colorRole(1), .colorRole(7),
               // Red again, written in other ways.
               .p3(r: 1, g: 0, b: 0, a: 1), .colorSet([P.ColorSetEntry(scheme: 255, contrast: 255, color: red)]),
               .colorSet([P.ColorSetEntry(scheme: 0, contrast: 255, color: red)]),
               .colorSet([P.ColorSetEntry(scheme: 255, contrast: 1, color: red)]), .colorSet([])]
    for f in floats {
        values.append(.p3(r: f, g: 0.48, b: 1, a: 1))
        values.append(.p3(r: 0, g: 0.48, b: 1, a: f))
        values.append(.mix(P.ColorMix(space: 2, hue: 0, share: f, alpha: 1, a: .colorRole(6), b: red)))
        values.append(.mix(P.ColorMix(space: 2, hue: 0, share: 0.2, alpha: f, a: .colorRole(6), b: red)))
        values.append(.mix(P.ColorMix(space: 2, hue: 0, share: 0.2, alpha: 1, a: .p3(r: f, g: 0, b: 0, a: 1), b: red)))
        values.append(.from(P.ColorFrom(model: 0, origin: .colorRole(0), channels: [[.channel(0)], [.number(f)]])))
        values.append(.from(P.ColorFrom(model: 0, origin: .p3(r: f, g: 0, b: 0, a: 1), channels: [[.channel(0)]])))
        values.append(.colorSet([P.ColorSetEntry(scheme: 1, contrast: 255, color: .p3(r: f, g: 0, b: 0, a: 1))]))
    }
    values += [
        .mix(P.ColorMix(space: 3, hue: 0, share: 0.2, alpha: 1, a: .colorRole(6), b: red)),
        .mix(P.ColorMix(space: 2, hue: 1, share: 0.2, alpha: 1, a: .colorRole(6), b: red)),
        .mix(P.ColorMix(space: 2, hue: 0, share: 0.2, alpha: 1, a: red, b: .colorRole(6))),
        .from(P.ColorFrom(model: 1, origin: .colorRole(0), channels: [[.channel(0)], [.number(0.5)]])),
        .from(P.ColorFrom(model: 0, origin: .colorRole(0), channels: [[.channel(0)], [.number(0.5), .apply(.mul)]])),
        .from(P.ColorFrom(model: 0, origin: .colorRole(0), channels: [[.channel(0)], [.channel(1)]])),
        .from(P.ColorFrom(model: 0, origin: .colorRole(0), channels: [[.channel(0)], [.number(0.5)], []])),
        .from(P.ColorFrom(model: 0, origin: .colorRole(0), channels: [[.channel(0)], [.apply(.add)]])),
    ]
    var same = 0
    for a in values {
        for b in values {
            let byText = "\(a)" == "\(b)"
            #expect(a.isSameColor(as: b) == byText, "\(a) and \(b)")
            if byText { same += 1 }
        }
    }
    // Every value is itself, the NaNs too, and some pairs of the list are one value (it repeats `everyValue`'s
    // colors on purpose).
    #expect(same > values.count)
}

@Test func theStyleIdIsALittleEndianU16() {
    let c = [UInt8]([0x2A, 0x01]).withUnsafeBytes { raw -> UInt16? in
        var cursor = P.ByteCursor(raw)
        return try? P.readStyleId(&cursor)
    }
    #expect(c == 0x012A)
    #expect(read([0x27]).error == .truncated, "half an id")
}

@Test func aBatchStopsWhereItCantGoOn() {
    var b = Bytes()
    b.record(39, .colorRole(8))
    b.record(40, .number(0.5))
    b.u16(41)
    b.u8(99)  // a tag this reader doesn't know
    b.record(42, .number(1))
    let out = read(b.b)
    #expect(out.records == [P.StyleRecord(id: 39, value: .colorRole(8)), P.StyleRecord(id: 40, value: .number(0.5))])
    #expect(out.error == .unknownTag(99))
    // A value cut short.
    var t = Bytes()
    t.record(39, .colorRole(8))
    t.u16(40)
    t.u8(1)
    t.raw([0, 0])
    #expect(read(t.b).records.count == 1)
    #expect(read(t.b).error == .truncated)
    #expect(read([]).records.isEmpty && read([]).error == nil)
}

@Test func unknownCodesInsideAValueStopTheBatch() {
    // Five functions of tag 7 (at most 4), a family of kind 2, a color set without any / any first.
    let cases: [[UInt8]] = [
        [7, 5] + Array(repeating: 0, count: 45),
        [12, 1, 2, 0],
        [8, 1, 0, 255, 5, 0, 0],
    ]
    for value in cases {
        #expect(read([38, 0] + value).error != nil, "\(value)")
    }
}

/// Every truncation of a batch either reads or stops with an error; the reader never traps.
@Test func truncationsAndFlipsNeverCrash() {
    var b = Bytes()
    for (i, v) in everyValue.enumerated() { b.record(UInt16(i), v) }
    for n in 0..<b.b.count { _ = read(Array(b.b.prefix(n))) }
    for i in stride(from: 0, to: b.b.count, by: 3) {
        for v: UInt8 in [0x00, 0x01, 0x7F, 0x80, 0xFF] {
            var m = b.b
            m[i] = v
            _ = read(m)
        }
    }
}

// MARK: - The style vectors Rust writes

/// `crates/css-paint/tests/vectors` of this repository, which `crates/css-paint/src/tests/vectors.rs`
/// writes.
private let vectorsDir: URL = {
    var u = URL(fileURLWithPath: #filePath)
    for _ in 0..<6 { u.deleteLastPathComponent() }
    return u.appendingPathComponent("crates/css-paint/tests/vectors")
}()

/// A line of `style-values.txt`: its kind (`value` or `reject`), the record's bytes, the rest of the line.
private struct VectorLine {
    let kind: String
    let record: [UInt8]
    let text: String
}

private func vectorLines() throws -> [VectorLine] {
    let text = try String(contentsOf: vectorsDir.appendingPathComponent("style-values.txt"), encoding: .utf8)
    return text.split(separator: "\n").map { line in
        let parts = line.split(separator: " ", maxSplits: 2).map(String.init)
        let hex = Array(parts[1].utf8)
        let record = stride(from: 0, to: hex.count, by: 2).map { UInt8(String(decoding: hex[$0..<$0 + 2], as: UTF8.self), radix: 16)! }
        return VectorLine(kind: parts[0], record: record, text: parts.count > 2 ? parts[2] : "")
    }
}

/// `crates/css-paint/tests/vectors/style-values.txt`, which Rust's `write_style_value` writes (its
/// test `the_committed_style_vectors_are_what_the_code_produces`): every `value` record reads whole
/// as one value, and the values carry every tag; every `reject` record (an unknown tag, or an
/// unknown code inside a value, or a color nested past the limit) stops the reader with `unknownTag`.
@Test func styleVectorRecordsReadAsRustWroteThem() throws {
    let lines = try vectorLines()
    let values = lines.filter { $0.kind == "value" }, rejects = lines.filter { $0.kind == "reject" }
    #expect(values.count > 100 && rejects.count >= 15, "\(values.count) values, \(rejects.count) rejects")
    #expect(lines.allSatisfy { $0.kind == "value" || $0.kind == "reject" }, "an unknown kind of line")
    var tags = Set<UInt8>()
    for v in values {
        if v.record.count > 2 { tags.insert(v.record[2]) }
        let (value, rest): (Result<StyleValue, Error>, Int) = v.record.withUnsafeBytes { raw in
            var c = P.ByteCursor(raw)
            do {
                _ = try P.readStyleId(&c)
                let value = try P.StyleValueReader.styleValue(&c)
                return (.success(value), c.remaining)
            } catch {
                return (.failure(error), c.remaining)
            }
        }
        switch value {
        case .success:
            #expect(rest == 0, "\(v.text): leaves \(rest) bytes")
            let out = read(v.record)
            #expect(out.error == nil && out.records.count == 1, "\(v.text): \(String(describing: out.error))")
        case .failure(let e):
            Issue.record("\(v.text): \(e)")
        }
    }
    #expect(tags == Set<UInt8>(0...24), "\(tags.sorted())")
    for r in rejects {
        let out = read(r.record)
        guard case .unknownTag(_)? = out.error else {
            Issue.record("\(r.text): \(out.records) \(String(describing: out.error))")
            continue
        }
        #expect(out.records.isEmpty, "\(r.text)")
    }
}

@Test func styleVectorValuesAsRustWroteThem() throws {
    // The text of each line is Rust's `Debug` of the value; a few, read here.
    let values = try vectorLines().filter { $0.kind == "value" }.flatMap { read($0.record).records.map(\.value) }
    #expect(values.contains(.p3(r: 1, g: 0, b: 0.25, a: 0.5)))
    #expect(values.contains(.rgba(r: 10, g: 132, b: 255, a: 255)), "background-color: #0a84ff")
    #expect(values.contains(.em(1.4)))
    #expect(values.contains { v in
        guard case .shadows(let s) = v, let c = s.first?.color, case .colorSet(let e) = c else { return false }
        return e.count == 4 && e[0].color == .rgba(r: 0, g: 0, b: 0, a: 255) && e[1].scheme == 1
    })
}

@Test func directionRecordRoundTrips() {
    var w = Bytes()
    w.record(CssPaint.SID.direction, .keyword(CssPaint.CssDirection.rtl.rawValue))
    w.record(CssPaint.SID.direction, .keyword(CssPaint.CssDirection.ltr.rawValue))
    w.record(CssPaint.SID.direction, .null)
    let out = read(w.b)
    #expect(out.error == nil)
    #expect(out.records == [
        CssPaint.StyleRecord(id: 196, value: .keyword(1)),
        CssPaint.StyleRecord(id: 196, value: .keyword(0)),
        CssPaint.StyleRecord(id: 196, value: .null),
    ])
}
#endif
