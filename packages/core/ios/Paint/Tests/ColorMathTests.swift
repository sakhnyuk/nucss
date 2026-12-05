// The color math against `color-vectors.json`: the numbers the core's
// `css_compiler::color` computes (written by crates/css-compiler/tests/color_vectors.rs), which the
// host's `Mix` and `From` must reproduce.
//
// Platform-independent. Compiled only with `-D CSS_PAINT_TESTS`.

#if CSS_PAINT_TESTS
import Foundation
import Testing
@testable import NitroCss

private typealias ColorSpaceCode = CssPaint.ColorSpaceCode
private typealias HueMethod = CssPaint.HueMethod
private typealias ColorChannels = CssPaint.ColorChannels
private typealias ColorModel = CssPaint.ColorModel
private typealias ProgramOp = CssPaint.ProgramOp
private typealias ColorMath = CssPaint.ColorMath

/// `crates/css-compiler/tests/vectors` of this repository, which
/// `crates/css-compiler/tests/color_vectors.rs` writes.
private let vectorsDir: URL = {
    var u = URL(fileURLWithPath: #filePath)
    for _ in 0..<6 { u.deleteLastPathComponent() }
    return u.appendingPathComponent("crates/css-compiler/tests/vectors")
}()

private let tolerance = 1e-4

/// The entries of one array of the file (`convert`, `wire`, `mix`, `relative`).
private func entries(_ key: String) -> [[String: Any]] {
    let url = vectorsDir.appendingPathComponent("color-vectors.json")
    guard let data = try? Data(contentsOf: url),
          let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
    else { fatalError("can't read \(url.path)") }
    return json[key] as? [[String: Any]] ?? []
}

private let spaceNames: [String: ColorSpaceCode] = [
    "srgb": .srgb, "srgb-linear": .srgbLinear, "oklab": .oklab, "oklch": .oklch, "lab": .lab,
    "lch": .lch, "hsl": .hsl, "hwb": .hwb, "xyz-d65": .xyzD65, "xyz-d50": .xyzD50,
    "display-p3": .displayP3, "a98-rgb": .a98Rgb, "prophoto-rgb": .prophotoRgb, "rec2020": .rec2020,
]

private let hueNames: [String: HueMethod] = [
    "shorter": .shorter, "longer": .longer, "increasing": .increasing, "decreasing": .decreasing,
]

private let opNames: [String] = [
    "+", "-", "*", "/", "min", "max", "clamp", "abs", "sign", "neg", "round", "mod", "rem", "pow",
    "sqrt", "exp", "log", "sin", "cos", "tan", "asin", "acos", "atan", "atan2", "hypot",
]

private func space(_ v: Any?) -> ColorSpaceCode {
    guard let name = v as? String, let s = spaceNames[name] else { fatalError("space \(String(describing: v))") }
    return s
}

private func numbers(_ v: Any?) -> [Double] {
    (v as? [Any] ?? []).map { ($0 as? NSNumber)?.doubleValue ?? .nan }
}

private func optionals(_ v: Any?) -> [Double?] {
    (v as? [Any] ?? []).map { ($0 as? NSNumber)?.doubleValue }
}

/// `{"space", "c", "alpha"}`.
private func color(_ v: Any?) -> (space: ColorSpaceCode, channels: ColorChannels) {
    let o = v as? [String: Any] ?? [:]
    return (space(o["space"]), ColorChannels(c: optionals(o["c"]), alpha: (o["alpha"] as? NSNumber)?.doubleValue))
}

private func model(_ name: String) -> ColorModel {
    switch name {
    case "rgb": return .rgb
    case "hsl": return .hsl
    case "hwb": return .hwb
    case "lab": return .lab
    case "lch": return .lch
    case "oklab": return .oklab
    case "oklch": return .oklch
    default:
        guard name.hasPrefix("color("), name.hasSuffix(")") else { fatalError("model \(name)") }
        return .color(space(String(name.dropFirst(6).dropLast())))
    }
}

/// `["c0", 0.5, "*"]`: channels, numbers (written from the `f32`), operations by CSS name.
private func program(_ v: Any?) -> [ProgramOp] {
    (v as? [Any] ?? []).map { item in
        if let s = item as? String {
            if s.hasPrefix("c"), let i = UInt8(s.dropFirst()) { return .channel(i) }
            guard let i = opNames.firstIndex(of: s) else { fatalError("op \(s)") }
            return .op(UInt8(2 + i))
        }
        return .number(Float((item as? NSNumber)?.doubleValue ?? .nan))
    }
}

private func close(_ a: [Double?], _ b: [Double?]) -> Bool {
    a.count == b.count && zip(a, b).allSatisfy { x, y in
        switch (x, y) {
        case (nil, nil): true
        case let (x?, y?): abs(x - y) < tolerance
        default: false
        }
    }
}

@Suite struct ColorMathTests {
    @Test func theVectorsAreThere() {
        #expect(entries("convert").count == 42)
        #expect(!entries("wire").isEmpty && !entries("mix").isEmpty && !entries("relative").isEmpty)
    }

    @Test func conversionsMatchTheCore() {
        for e in entries("convert") {
            let from = space(e["from"]), to = space(e["to"])
            let input = numbers(e["in"])
            let out = ColorMath.convert(ColorChannels(input[0], input[1], input[2], alpha: 1), from: from, to: to)
            #expect(close(out.c, optionals(e["out"])), "\(from) → \(to) of \(input): \(out.c)")
        }
    }

    @Test func wireFormsMatchTheCore() {
        for e in entries("wire") {
            let s = space(e["space"])
            let i = numbers(e["in"])
            let w = ColorMath.toWire(s, ColorChannels(i[0], i[1], i[2], alpha: i[3]))
            if let rgba = e["rgba"] as? [NSNumber] {
                let want = rgba.map(\.uint8Value)
                #expect(w == .rgba(r: want[0], g: want[1], b: want[2], a: want[3]), "\(s) \(i): \(w)")
            } else {
                let want = numbers(e["p3"])
                guard case let .p3(r, g, b, a) = w else {
                    Issue.record("\(s) \(i): \(w), want p3 \(want)")
                    continue
                }
                #expect(close([r, g, b, a], want), "\(s) \(i): \(w), want p3 \(want)")
            }
        }
    }

    @Test func mixesMatchTheCore() {
        for e in entries("mix") {
            let s = space(e["space"])
            guard let hue = hueNames[e["hue"] as? String ?? ""] else { fatalError("hue") }
            let out = ColorMath.mix(
                space: s, hue: hue, a: color(e["a"]), b: color(e["b"]),
                share: (e["share"] as? NSNumber)?.doubleValue ?? .nan,
                alphaMultiplier: (e["alpha"] as? NSNumber)?.doubleValue ?? .nan
            )
            let want = color(e["out"])
            #expect(want.space == s)
            #expect(close(out.c + [out.alpha], want.channels.c + [want.channels.alpha]), "mix in \(s) \(hue): \(out), want \(want.channels)")
        }
    }

    @Test func relativeColorsMatchTheCore() {
        for e in entries("relative") {
            let m = model(e["model"] as? String ?? "")
            let programs = (e["programs"] as? [Any] ?? []).map(program)
            let out = ColorMath.relative(model: m, origin: color(e["origin"]), programs: programs)
            let want = color(e["out"])
            #expect(out.space == want.space, "\(m)")
            #expect(close(out.channels.c + [out.channels.alpha], want.channels.c + [want.channels.alpha]), "\(m): \(out.channels), want \(want.channels)")
            #expect(ColorMath.relative(modelCode: m.code, origin: color(e["origin"]), programs: programs)?.space == want.space)
        }
    }

    @Test func programsEndWithOneFiniteValue() {
        let env = [1.0, 2.0, 3.0, 0.5]
        #expect(ColorMath.run([.channel(3), .number(2), .op(4)], env: env) == 1)
        #expect(ColorMath.run([.number(1), .number(2)], env: env) == nil, "two values")
        #expect(ColorMath.run([.op(2)], env: env) == nil, "operands missing")
        #expect(ColorMath.run([.number(1), .number(0), .op(5)], env: env) == nil, "not finite")
        #expect(ColorMath.run([.channel(4)], env: env) == nil, "no such channel")
        #expect(ColorMath.run([.number(1), .op(27)], env: env) == nil, "unknown operation")
        #expect(ColorMath.run([.number(-7), .number(3), .op(13)], env: env) == 2, "mod takes the divisor's sign")
        #expect(ColorMath.run([.number(-7), .number(3), .op(14)], env: env) == -1)
        #expect(ColorMath.run([.number(0), .number(5), .number(3), .op(8)], env: env) == 3)
        #expect(ColorMath.run([.number(2.5), .number(1), .op(12)], env: env) == 3, "half away from zero")
        // A program that gives nothing is the channel's `none`, 0.
        let r = ColorMath.relative(model: .rgb, origin: (.srgb, ColorMath.srgb8(255, 0, 0, 255)),
                                   programs: [[.channel(0)], [], [.number(1), .number(1)], [.channel(3)]])
        #expect(r.channels == ColorChannels(1, 0, 0, alpha: 1))
        #expect(ColorMath.relative(modelCode: 9, origin: (.srgb, ColorMath.srgb8(0, 0, 0, 255)), programs: []) == nil)
    }

    @Test func hueMethods() {
        #expect(ColorMath.fixHues(10, 350, .shorter) == (10, -10))
        #expect(ColorMath.fixHues(10, 350, .longer) == (10, 350))
        #expect(ColorMath.fixHues(350, 10, .increasing) == (350, 370))
        #expect(ColorMath.fixHues(10, 350, .decreasing) == (10, -10))
        let gray = ColorMath.convert(ColorMath.srgb8(128, 128, 128, 255), from: .srgb, to: .oklch)
        #expect(gray.c[2] == nil, "an achromatic color's hue is missing")
        #expect(HueMethod.fromWire(9) == .shorter && ColorSpaceCode.fromWire(99) == .xyzD65)
    }
}
#endif
