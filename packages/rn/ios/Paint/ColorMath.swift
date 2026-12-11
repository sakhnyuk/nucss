// The color math of CSS Color 4 and 5, the same as `css_compiler::color`: conversions
// between every color space CSS names, gamut mapping (CSS Color 4 §13.2), `color-mix()` (CSS
// Color 5 §2) and the channel programs of relative colors (CSS Color 5 §4). The host evaluates
// `Mix` and `From` with it; `color-vectors.json` proves it against the core's.
//
// Numbers are `Double`; the matrices are CSS Color 4's sample code (§18), digits as written there
// and in color.rs. Platform-independent: no UIKit.

internal import Foundation

extension CssPaint {
    /// A color space by its code on the wire: of `color-mix()`, of a gradient's interpolation, of
    /// `color()`.
    enum ColorSpaceCode: UInt8, Sendable, CaseIterable {
        case srgb = 0
        case srgbLinear = 1
        case oklab = 2
        case oklch = 3
        case lab = 4
        case lch = 5
        case hsl = 6
        case hwb = 7
        case xyzD65 = 8
        case xyzD50 = 9
        case displayP3 = 10
        case a98Rgb = 11
        case prophotoRgb = 12
        case rec2020 = 13

        /// The space of a wire code; a code this version doesn't know is taken as XYZ D65, as the
        /// core takes it (its channels pass through unconverted).
        static func fromWire(_ code: UInt8) -> ColorSpaceCode {
            ColorSpaceCode(rawValue: code) ?? .xyzD65
        }
    }

    /// The hue interpolation method of a polar space (CSS Color 4 §12.4), by its wire code.
    enum HueMethod: UInt8, Sendable, CaseIterable {
        case shorter = 0
        case longer = 1
        case increasing = 2
        case decreasing = 3

        /// The method of a wire code; a code this version doesn't know is `shorter`, as in the core.
        static func fromWire(_ code: UInt8) -> HueMethod {
            HueMethod(rawValue: code) ?? .shorter
        }
    }

    /// The function of a relative color (CSS Color 5 §4): what its channels are.
    enum ColorModel: Equatable, Sendable {
        /// `rgb()`: r, g, b 0–255.
        case rgb
        /// `hsl()`: h in degrees, s and l 0–100.
        case hsl
        /// `hwb()`: h in degrees, w and b 0–100.
        case hwb
        /// `lab()`: l 0–100, a and b.
        case lab
        /// `lch()`: l 0–100, c, h in degrees.
        case lch
        /// `oklab()`: l 0–1, a and b.
        case oklab
        /// `oklch()`: l 0–1, c, h in degrees.
        case oklch
        /// `color(<space> …)`: the space's channels, 0–1.
        case color(ColorSpaceCode)

        /// `color(<space>)` is `16 +` the space's code.
        static let colorBase: UInt8 = 16

        /// The model of a wire code; `nil` for a code this version doesn't know (7–15).
        init?(code: UInt8) {
            switch code {
            case 0: self = .rgb
            case 1: self = .hsl
            case 2: self = .hwb
            case 3: self = .lab
            case 4: self = .lch
            case 5: self = .oklab
            case 6: self = .oklch
            case let c where c >= ColorModel.colorBase:
                self = .color(.fromWire(c - ColorModel.colorBase))
            default: return nil
            }
        }

        /// The code on the wire.
        var code: UInt8 {
            switch self {
            case .rgb: 0
            case .hsl: 1
            case .hwb: 2
            case .lab: 3
            case .lch: 4
            case .oklab: 5
            case .oklch: 6
            case .color(let s): ColorModel.colorBase + s.rawValue
            }
        }
    }

    /// One instruction of a channel program (`From`): a postfix program over the
    /// origin's channels in the function's model.
    enum ProgramOp: Equatable, Sendable {
        /// Push the origin's channel: 0–2 the color's, 3 its alpha (code 0, then the index).
        case channel(UInt8)
        /// Push a number (code 1, then the `f32`).
        case number(Float)
        /// Pop the operands of an operation (codes 2–26) and push its result.
        case op(UInt8)
    }

    /// Three channels and an alpha; a channel may be missing (`none`, a powerless hue).
    struct ColorChannels: Equatable, Sendable {
        /// Always three channels.
        var c: [Double?]
        var alpha: Double?

        init(c: [Double?], alpha: Double?) {
            precondition(c.count == 3, "a color has three channels")
            self.c = c
            self.alpha = alpha
        }

        init(_ c0: Double, _ c1: Double, _ c2: Double, alpha: Double) {
            self.c = [c0, c1, c2]
            self.alpha = alpha
        }

        /// The channels with a missing one as 0 (CSS: `none` is 0 where a value is needed).
        var values: [Double] { c.map { $0 ?? 0 } }

        /// The alpha with a missing one as 0.
        var alphaValue: Double { alpha ?? 0 }
    }

    /// What a computed color is on the wire: sRGB 8-bit when it fits sRGB, else display-p3 mapped
    /// into its gamut.
    enum ColorWire: Equatable, Sendable {
        case rgba(r: UInt8, g: UInt8, b: UInt8, a: UInt8)
        /// display-p3, gamma-encoded, 0–1, straight alpha.
        case p3(r: Double, g: Double, b: Double, a: Double)
    }

    /// The color math: every function of `css_compiler::color`.
    enum ColorMath {
        typealias M3 = [[Double]]

        static func mul(_ m: M3, _ v: [Double]) -> [Double] {
            [
                m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
                m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
                m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
            ]
        }

        static let srgbToXYZ: M3 = [
            [0.41239079926595934, 0.357584339383878, 0.1804807884018343],
            [0.21263900587151027, 0.715168678767756, 0.07219231536073371],
            [0.01933081871559182, 0.11919477979462598, 0.9505321522496607],
        ]
        static let xyzToSRGB: M3 = [
            [3.2409699419045226, -1.537383177570094, -0.4986107602930034],
            [-0.9692436362808796, 1.8759675015077202, 0.04155505740717559],
            [0.05563007969699366, -0.20397695888897652, 1.0569715142428786],
        ]
        static let p3ToXYZ: M3 = [
            [0.4865709486482162, 0.26566769316909306, 0.1982172852343625],
            [0.2289745640697488, 0.6917385218365064, 0.079286914093745],
            [0.0, 0.04511338185890264, 1.043944368900976],
        ]
        static let xyzToP3: M3 = [
            [2.493496911941425, -0.9313836179191239, -0.40271078445071684],
            [-0.8294889695615747, 1.7626640603183463, 0.023624685841943577],
            [0.03584583024378447, -0.07617238926804182, 0.9568845240076872],
        ]
        static let a98ToXYZ: M3 = [
            [0.5766690429101305, 0.1855582379065463, 0.1882286462349947],
            [0.29734497525053605, 0.6273635662554661, 0.07529145849399788],
            [0.02703136138641234, 0.07068885253582723, 0.9913375368376388],
        ]
        static let xyzToA98: M3 = [
            [2.0415879038107465, -0.5650069742788596, -0.34473135077832956],
            [-0.9692436362808795, 1.8759675015077202, 0.04155505740717557],
            [0.013444280632031142, -0.11836239223101838, 1.0151749943912054],
        ]
        static let prophotoToXYZ50: M3 = [
            [0.7977666449006423, 0.13518129740053308, 0.0313477341283922],
            [0.2880748288194013, 0.711835234241873, 0.00008993693872564],
            [0.0, 0.0, 0.8251046025104602],
        ]
        static let xyz50ToProphoto: M3 = [
            [1.3457868816471583, -0.25557208737979464, -0.05110186497554526],
            [-0.5446307051249019, 1.5082477428451468, 0.02052744743642139],
            [0.0, 0.0, 1.2119675456389452],
        ]
        static let rec2020ToXYZ: M3 = [
            [0.6369580483012914, 0.14461690358620832, 0.1688809751641721],
            [0.2627002120112671, 0.6779980715188708, 0.05930171646986196],
            [0.0, 0.028072693049087428, 1.060985057710791],
        ]
        static let xyzToRec2020: M3 = [
            [1.716651187971268, -0.355670783776392, -0.253366281373660],
            [-0.666684351832489, 1.616481236634939, 0.0157685458139111],
            [0.017639857445311, -0.042770613257809, 0.942103121235474],
        ]
        static let d65ToD50: M3 = [
            [1.0479298208405488, 0.022946793341019088, -0.05019222954313557],
            [0.029627815688159344, 0.990434484573249, -0.01707382502938514],
            [-0.009243058152591178, 0.015055144896577895, 0.7518742899580008],
        ]
        static let d50ToD65: M3 = [
            [0.9554734527042182, -0.023098536874261423, 0.0632593086610217],
            [-0.028369706963208136, 1.0099954580058226, 0.021041398966943008],
            [0.012314001688319899, -0.020507696433477912, 1.3303659366080753],
        ]
        static let xyzToLMS: M3 = [
            [0.8190224379967030, 0.3619062600528904, -0.1288737815209879],
            [0.0329836539323885, 0.9292868615863434, 0.0361446663506424],
            [0.0481771893596242, 0.2642395317527308, 0.6335478284694309],
        ]
        static let lmsToOklab: M3 = [
            [0.2104542683093140, 0.7936177747023054, -0.0040720430116193],
            [1.9779985324311684, -2.4285922420485799, 0.4505937096174110],
            [0.0259040424655478, 0.7827717124575296, -0.8086757549230774],
        ]
        static let oklabToLMS: M3 = [
            [1.0, 0.3963377773761749, 0.2158037573099136],
            [1.0, -0.1055613458156586, -0.0638541728258133],
            [1.0, -0.0894841775298119, -1.2914855480194092],
        ]
        static let lmsToXYZ: M3 = [
            [1.2268798758459243, -0.5578149944602171, 0.2813910456659647],
            [-0.0405757452148008, 1.1122868032803170, -0.0717110580655164],
            [-0.0763729366746601, -0.4214933324022432, 1.5869240198367816],
        ]
        static let d50White: [Double] = [0.3457 / 0.3585, 1.0, (1.0 - 0.3457 - 0.3585) / 0.3585]

        // MARK: Rust's f64 semantics

        /// `f64::signum`: 1 for +0 and above, -1 for -0 and below, NaN for NaN.
        static func signum(_ v: Double) -> Double {
            if v.isNaN { return .nan }
            return v.sign == .minus ? -1 : 1
        }

        /// `f64::rem_euclid`: the remainder, never negative.
        static func remEuclid(_ v: Double, _ rhs: Double) -> Double {
            let r = v.truncatingRemainder(dividingBy: rhs)
            return r < 0 ? r + abs(rhs) : r
        }

        /// `f64::clamp`: NaN stays NaN.
        static func clamp(_ v: Double, _ lo: Double, _ hi: Double) -> Double {
            var x = v
            if x < lo { x = lo }
            if x > hi { x = hi }
            return x
        }

        /// `f64::min` / `f64::max`: a NaN operand gives the other.
        static func fmin(_ a: Double, _ b: Double) -> Double { Double.minimum(a, b) }
        static func fmax(_ a: Double, _ b: Double) -> Double { Double.maximum(a, b) }

        static func toDegrees(_ v: Double) -> Double { v * (180.0 / Double.pi) }
        static func toRadians(_ v: Double) -> Double { v * (Double.pi / 180.0) }

        // MARK: Transfer functions

        static func srgbLin(_ c: Double) -> Double {
            let a = abs(c)
            return a <= 0.04045 ? c / 12.92 : signum(c) * pow((a + 0.055) / 1.055, 2.4)
        }

        static func srgbGam(_ c: Double) -> Double {
            let a = abs(c)
            return a > 0.0031308 ? signum(c) * (1.055 * pow(a, 1.0 / 2.4) - 0.055) : 12.92 * c
        }

        static func a98Lin(_ c: Double) -> Double { signum(c) * pow(abs(c), 563.0 / 256.0) }
        static func a98Gam(_ c: Double) -> Double { signum(c) * pow(abs(c), 256.0 / 563.0) }

        static func prophotoLin(_ c: Double) -> Double {
            let a = abs(c)
            return a <= 16.0 / 512.0 ? c / 16.0 : signum(c) * pow(a, 1.8)
        }

        static func prophotoGam(_ c: Double) -> Double {
            let a = abs(c)
            return a >= 1.0 / 512.0 ? signum(c) * pow(a, 1.0 / 1.8) : 16.0 * c
        }

        static let recA: Double = 1.09929682680944
        static let recB: Double = 0.018053968510807

        static func rec2020Lin(_ c: Double) -> Double {
            let a = abs(c)
            return a < recB * 4.5 ? c / 4.5 : signum(c) * pow((a + recA - 1.0) / recA, 1.0 / 0.45)
        }

        static func rec2020Gam(_ c: Double) -> Double {
            let a = abs(c)
            return a > recB ? signum(c) * (recA * pow(a, 0.45) - (recA - 1.0)) : 4.5 * c
        }

        // MARK: Lab, OKLab, polar, HSL, HWB

        static let labK: Double = 24389.0 / 27.0
        static let labE: Double = 216.0 / 24389.0

        static func labToXYZ50(_ lab: [Double]) -> [Double] {
            let (l, a, b) = (lab[0], lab[1], lab[2])
            let f1 = (l + 16.0) / 116.0
            let f0 = a / 500.0 + f1
            let f2 = f1 - b / 200.0
            let x = f0 * f0 * f0 > labE ? f0 * f0 * f0 : (116.0 * f0 - 16.0) / labK
            let y = l > labK * labE ? f1 * f1 * f1 : l / labK
            let z = f2 * f2 * f2 > labE ? f2 * f2 * f2 : (116.0 * f2 - 16.0) / labK
            return [x * d50White[0], y * d50White[1], z * d50White[2]]
        }

        static func xyz50ToLab(_ xyz: [Double]) -> [Double] {
            func f(_ v: Double) -> Double { v > labE ? cbrt(v) : (labK * v + 16.0) / 116.0 }
            let x = f(xyz[0] / d50White[0])
            let y = f(xyz[1] / d50White[1])
            let z = f(xyz[2] / d50White[2])
            return [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
        }

        static func oklabToXYZ(_ lab: [Double]) -> [Double] {
            let lms = mul(oklabToLMS, lab).map { $0 * $0 * $0 }
            return mul(lmsToXYZ, lms)
        }

        static func xyzToOklab(_ xyz: [Double]) -> [Double] {
            let lms = mul(xyzToLMS, xyz).map { cbrt($0) }
            return mul(lmsToOklab, lms)
        }

        static func toPolar(_ lab: [Double]) -> [Double] {
            let (l, a, b) = (lab[0], lab[1], lab[2])
            let c = (a * a + b * b).squareRoot()
            let h = remEuclid(toDegrees(atan2(b, a)), 360.0)
            return [l, c, h]
        }

        static func fromPolar(_ lch: [Double]) -> [Double] {
            let r = toRadians(lch[2])
            return [lch[0], lch[1] * cos(r), lch[1] * sin(r)]
        }

        /// HSL (s, l 0–100) from sRGB (0–1).
        static func srgbToHSL(_ rgb: [Double]) -> [Double] {
            let (r, g, b) = (rgb[0], rgb[1], rgb[2])
            let mx = fmax(fmax(r, g), b)
            let mn = fmin(fmin(r, g), b)
            let l = (mx + mn) / 2.0
            let d = mx - mn
            var h = 0.0
            var s = 0.0
            if d != 0.0 {
                s = (l == 0.0 || l == 1.0) ? 0.0 : (mx - l) / fmin(l, 1.0 - l)
                if mx == r {
                    h = (g - b) / d + (g < b ? 6.0 : 0.0)
                } else if mx == g {
                    h = (b - r) / d + 2.0
                } else {
                    h = (r - g) / d + 4.0
                }
                h *= 60.0
            }
            // A negative saturation (an out-of-gamut color) flips the hue (CSS Color 4 §18).
            if s < 0.0 {
                h += 180.0
                s = abs(s)
            }
            return [remEuclid(h, 360.0), s * 100.0, l * 100.0]
        }

        static func hslToSRGB(_ hsl: [Double]) -> [Double] {
            let s = hsl[1] / 100.0
            let l = hsl[2] / 100.0
            let h = remEuclid(hsl[0], 360.0)
            func f(_ n: Double) -> Double {
                let k = (n + h / 30.0).truncatingRemainder(dividingBy: 12.0)
                let a = s * fmin(l, 1.0 - l)
                return l - a * clamp(fmin(k - 3.0, 9.0 - k), -1.0, 1.0)
            }
            return [f(0.0), f(8.0), f(4.0)]
        }

        static func hwbToSRGB(_ hwb: [Double]) -> [Double] {
            let w = hwb[1] / 100.0
            let b = hwb[2] / 100.0
            if w + b >= 1.0 {
                let g = w / (w + b)
                return [g, g, g]
            }
            return hslToSRGB([hwb[0], 100.0, 50.0]).map { $0 * (1.0 - w - b) + w }
        }

        static func srgbToHWB(_ rgb: [Double]) -> [Double] {
            let h = srgbToHSL(rgb)[0]
            let w = fmin(fmin(rgb[0], rgb[1]), rgb[2])
            let b = 1.0 - fmax(fmax(rgb[0], rgb[1]), rgb[2])
            return [h, w * 100.0, b * 100.0]
        }

        // MARK: Conversion

        /// The channels of `space` as XYZ D65.
        static func toXYZ(_ space: ColorSpaceCode, _ c: [Double]) -> [Double] {
            switch space {
            case .srgb: mul(srgbToXYZ, c.map(srgbLin))
            case .srgbLinear: mul(srgbToXYZ, c)
            case .displayP3: mul(p3ToXYZ, c.map(srgbLin))
            case .a98Rgb: mul(a98ToXYZ, c.map(a98Lin))
            case .prophotoRgb: mul(d50ToD65, mul(prophotoToXYZ50, c.map(prophotoLin)))
            case .rec2020: mul(rec2020ToXYZ, c.map(rec2020Lin))
            case .xyzD50: mul(d50ToD65, c)
            case .lab: mul(d50ToD65, labToXYZ50(c))
            case .lch: mul(d50ToD65, labToXYZ50(fromPolar(c)))
            case .oklab: oklabToXYZ(c)
            case .oklch: oklabToXYZ(fromPolar(c))
            case .hsl: mul(srgbToXYZ, hslToSRGB(c).map(srgbLin))
            case .hwb: mul(srgbToXYZ, hwbToSRGB(c).map(srgbLin))
            case .xyzD65: c
            }
        }

        /// XYZ D65 as the channels of `space`.
        static func fromXYZ(_ space: ColorSpaceCode, _ xyz: [Double]) -> [Double] {
            switch space {
            case .srgb: mul(xyzToSRGB, xyz).map(srgbGam)
            case .srgbLinear: mul(xyzToSRGB, xyz)
            case .displayP3: mul(xyzToP3, xyz).map(srgbGam)
            case .a98Rgb: mul(xyzToA98, xyz).map(a98Gam)
            case .prophotoRgb: mul(xyz50ToProphoto, mul(d65ToD50, xyz)).map(prophotoGam)
            case .rec2020: mul(xyzToRec2020, xyz).map(rec2020Gam)
            case .xyzD50: mul(d65ToD50, xyz)
            case .lab: xyz50ToLab(mul(d65ToD50, xyz))
            case .lch: toPolar(xyz50ToLab(mul(d65ToD50, xyz)))
            case .oklab: xyzToOklab(xyz)
            case .oklch: toPolar(xyzToOklab(xyz))
            case .hsl: srgbToHSL(mul(xyzToSRGB, xyz).map(srgbGam))
            case .hwb: srgbToHWB(mul(xyzToSRGB, xyz).map(srgbGam))
            case .xyzD65: xyz
            }
        }

        /// Converts channels between spaces; a powerless hue of the result is missing (CSS Color 4
        /// §4.4: an achromatic color's hue).
        static func convert(_ c: ColorChannels, from: ColorSpaceCode, to: ColorSpaceCode) -> ColorChannels {
            if from == to { return c }
            let out = fromXYZ(to, toXYZ(from, c.values))
            var ch = ColorChannels(c: out.map { Optional($0) }, alpha: c.alpha)
            if let h = hueIndex(to) {
                let chroma: Double = switch to {
                case .hsl: out[1]
                case .hwb: 100.0 - out[1] - out[2]
                case .lch: out[1]
                default: out[1] * 100.0
                }
                if abs(chroma) < 1e-4 * (to == .lch ? 100.0 : 1.0) {
                    ch.c[h] = nil
                }
            }
            return ch
        }

        /// The index of the hue channel of a polar space.
        static func hueIndex(_ space: ColorSpaceCode) -> Int? {
            switch space {
            case .hsl, .hwb: 0
            case .lch, .oklch: 2
            default: nil
            }
        }

        // MARK: Gamut mapping and the wire

        /// Whether RGB channels (0–1) are inside the gamut, with CSS's tolerance for rounding.
        static func inUnit(_ c: [Double]) -> Bool {
            c.allSatisfy { $0 >= -1e-5 && $0 <= 1.0 + 1e-5 }
        }

        /// The ΔE of OKLab (CSS Color 4 §13.1.3).
        static func deltaEOK(_ a: [Double], _ b: [Double]) -> Double {
            let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
            return (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).squareRoot()
        }

        /// CSS Color 4 §13.2's gamut mapping into `dest` (an RGB space): chroma reduced in OKLCh
        /// until the clipped color is within a just-noticeable difference. The result's channels are
        /// in `dest`, 0–1.
        static func gamutMap(xyz: [Double], into dest: ColorSpaceCode) -> [Double] {
            let jnd = 0.02
            let eps = 0.0001
            func clip(_ c: [Double]) -> [Double] { c.map { clamp($0, 0.0, 1.0) } }
            let direct = fromXYZ(dest, xyz)
            if inUnit(direct) { return clip(direct) }
            let origin = toPolar(xyzToOklab(xyz))
            if origin[0] >= 1.0 { return [1.0, 1.0, 1.0] }
            if origin[0] <= 0.0 { return [0.0, 0.0, 0.0] }
            func inDest(_ lch: [Double]) -> Bool { inUnit(fromXYZ(dest, oklabToXYZ(fromPolar(lch)))) }
            func clippedOf(_ lch: [Double]) -> [Double] { clip(fromXYZ(dest, oklabToXYZ(fromPolar(lch)))) }
            func oklabOf(_ c: [Double]) -> [Double] { xyzToOklab(toXYZ(dest, c)) }
            var clipped = clippedOf(origin)
            if deltaEOK(oklabOf(clipped), fromPolar(origin)) < jnd { return clipped }
            var mn = 0.0
            var mx = origin[1]
            var minIn = true
            while mx - mn > eps {
                let chroma = (mn + mx) / 2.0
                let current = [origin[0], chroma, origin[2]]
                if minIn && inDest(current) {
                    mn = chroma
                    continue
                }
                clipped = clippedOf(current)
                let e = deltaEOK(oklabOf(clipped), fromPolar(current))
                if e < jnd {
                    if jnd - e < eps { return clipped }
                    minIn = false
                    mn = chroma
                } else {
                    mx = chroma
                }
            }
            return clipped
        }

        /// The wire form of a color of `space`: `Rgba` within half a step of 8-bit sRGB, else `P3`
        /// mapped into display-p3's gamut.
        static func toWire(_ space: ColorSpaceCode, _ c: ColorChannels) -> ColorWire {
            let a = clamp(c.alphaValue, 0.0, 1.0)
            let xyz = toXYZ(space, c.values)
            let srgb = fromXYZ(.srgb, xyz)
            // Snapped to a millionth first: `90.49999999` from float noise is the `90.5` CSS means,
            // which rounds up, as browsers serialize it. Rounded half away from zero, as Rust rounds;
            // the cast saturates as Rust's `as u8` does (NaN is 0).
            func u8Of(_ v: Double) -> UInt8 {
                let r = ((clamp(v, 0.0, 1.0) * 255.0 * 1e6).rounded() / 1e6).rounded()
                if r.isNaN { return 0 }
                return UInt8(clamp(r, 0.0, 255.0))
            }
            let half = 0.5 / 255.0
            if srgb.allSatisfy({ $0 >= -half && $0 <= 1.0 + half }) {
                return .rgba(r: u8Of(srgb[0]), g: u8Of(srgb[1]), b: u8Of(srgb[2]), a: u8Of(a))
            }
            let p3 = gamutMap(xyz: xyz, into: .displayP3)
            return .p3(r: p3[0], g: p3[1], b: p3[2], a: a)
        }

        /// sRGB 8-bit (`Rgba`) as channels.
        static func srgb8(_ r: UInt8, _ g: UInt8, _ b: UInt8, _ a: UInt8) -> ColorChannels {
            func f(_ v: UInt8) -> Double { Double(v) / 255.0 }
            return ColorChannels(f(r), f(g), f(b), alpha: f(a))
        }

        /// display-p3 0–1 (`P3`) as channels.
        static func p3(_ r: Double, _ g: Double, _ b: Double, _ a: Double) -> ColorChannels {
            ColorChannels(r, g, b, alpha: a)
        }

        // MARK: color-mix()

        /// `color-mix()` of two colors in `space` (CSS Color 5 §2): `share` is `b`'s, 0–1, and
        /// `alphaMultiplier` the multiplier of shares that add up to less than 100%. Premultiplied;
        /// hues by `hue`. The result is in `space`.
        static func mix(
            space: ColorSpaceCode,
            hue: HueMethod,
            a: (space: ColorSpaceCode, channels: ColorChannels),
            b: (space: ColorSpaceCode, channels: ColorChannels),
            share: Double,
            alphaMultiplier: Double
        ) -> ColorChannels {
            var ca = convert(a.channels, from: a.space, to: space)
            var cb = convert(b.channels, from: b.space, to: space)
            // A missing component takes the other color's (CSS Color 4 §12.2).
            for i in 0..<3 {
                switch (ca.c[i], cb.c[i]) {
                case (nil, let v?): ca.c[i] = v
                case (let v?, nil): cb.c[i] = v
                default: break
                }
            }
            switch (ca.alpha, cb.alpha) {
            case (nil, let v?): ca.alpha = v
            case (let v?, nil): cb.alpha = v
            default: break
            }
            let h = hueIndex(space)
            if let i = h, let x = ca.c[i], let y = cb.c[i] {
                let (fx, fy) = fixHues(x, y, hue)
                ca.c[i] = fx
                cb.c[i] = fy
            }
            let aa = ca.alphaValue
            let ab = cb.alphaValue
            let t = share
            let alpha = aa * (1.0 - t) + ab * t
            var out: [Double?] = [nil, nil, nil]
            for i in 0..<3 {
                guard let x = ca.c[i], let y = cb.c[i] else { continue }
                if i == h {
                    out[i] = remEuclid(x * (1.0 - t) + y * t, 360.0)
                } else if alpha == 0.0 {
                    out[i] = x * (1.0 - t) + y * t
                } else {
                    out[i] = (x * aa * (1.0 - t) + y * ab * t) / alpha
                }
            }
            return ColorChannels(c: out, alpha: alpha * alphaMultiplier)
        }

        /// Two hues adjusted for interpolation by `method` (CSS Color 4 §12.4).
        static func fixHues(_ a: Double, _ b: Double, _ method: HueMethod) -> (Double, Double) {
            let a = remEuclid(a, 360.0)
            var b = remEuclid(b, 360.0)
            let d = b - a
            switch method {
            case .longer:
                if d >= 0.0 && d < 180.0 && d != 0.0 {
                    b -= 360.0
                } else if d >= -180.0 && d <= 0.0 && d != 0.0 {
                    b += 360.0
                }
            case .increasing:
                if d < 0.0 { b += 360.0 }
            case .decreasing:
                if d > 0.0 { b -= 360.0 }
            case .shorter:
                if d > 180.0 {
                    b -= 360.0
                } else if d < -180.0 {
                    b += 360.0
                }
            }
            return (a, b)
        }

        // MARK: Relative colors

        /// The space of a relative color's function, the scale from the function's channel to the
        /// space's, and the factor of its channels' percentages: `rgb()` 0–255, `hsl()`/`hwb()` 0–100
        /// with the hue in degrees, `lab()` `l` 0–100 and `a`/`b` of ±125, `lch()` `c` of 150,
        /// `oklab()` `l` 0–1 and `a`/`b` of ±0.4, `oklch()` `c` of 0.4, `color()` 0–1.
        static func modelSpace(_ model: ColorModel) -> (space: ColorSpaceCode, scale: [Double], percent: [Double]) {
            switch model {
            case .rgb: (.srgb, [1.0 / 255.0, 1.0 / 255.0, 1.0 / 255.0], [255.0, 255.0, 255.0])
            case .hsl: (.hsl, [1.0, 1.0, 1.0], [1.0, 1.0, 1.0])
            case .hwb: (.hwb, [1.0, 1.0, 1.0], [1.0, 1.0, 1.0])
            case .lab: (.lab, [1.0, 1.0, 1.0], [1.0, 1.25, 1.25])
            case .lch: (.lch, [1.0, 1.0, 1.0], [1.0, 1.5, 1.0])
            case .oklab: (.oklab, [1.0, 1.0, 1.0], [0.01, 0.004, 0.004])
            case .oklch: (.oklch, [1.0, 1.0, 1.0], [0.01, 0.004, 1.0])
            case .color(let s): (s, [1.0, 1.0, 1.0], [0.01, 0.01, 0.01])
            }
        }

        /// How many operands an operation of a channel program takes; `nil` for a code that isn't
        /// one (2–26).
        static func arity(ofOp code: UInt8) -> Int? {
            switch code {
            case 8: 3 // clamp
            case 9, 10, 11, 16, 17, 18, 19, 20, 21, 22, 23, 24: 1
            case 2...26: 2
            default: nil
            }
        }

        /// Runs a channel program (CSS Color 5 §4.1) over the origin's channels `env` (the three of
        /// the function, then alpha): the channel, or `nil` for a program that doesn't end with one
        /// finite value (the channel's `none`).
        static func run(_ program: [ProgramOp], env: [Double]) -> Double? {
            var stack: [Double] = []
            stack.reserveCapacity(4)
            for op in program {
                switch op {
                case .channel(let i):
                    guard Int(i) < env.count else { return nil }
                    stack.append(env[Int(i)])
                case .number(let v):
                    stack.append(Double(v))
                case .op(let code):
                    guard let n = arity(ofOp: code), stack.count >= n else { return nil }
                    let args = Array(stack.suffix(n))
                    stack.removeLast(n)
                    let v: Double
                    switch code {
                    case 2: v = args[0] + args[1]
                    case 3: v = args[0] - args[1]
                    case 4: v = args[0] * args[1]
                    case 5: v = args[0] / args[1]
                    case 6: v = fmin(args[0], args[1])
                    case 7: v = fmax(args[0], args[1])
                    case 8: v = fmin(fmax(args[1], args[0]), args[2]) // clamp(lo, v, hi)
                    case 9: v = abs(args[0])
                    case 10: v = args[0] == 0.0 ? 0.0 : signum(args[0])
                    case 11: v = -args[0]
                    case 12: v = (args[0] / args[1]).rounded() * args[1]
                    // CSS's `mod()` takes the sign of the divisor.
                    case 13: v = args[0] - args[1] * (args[0] / args[1]).rounded(.down)
                    case 14: v = args[0].truncatingRemainder(dividingBy: args[1])
                    case 15: v = pow(args[0], args[1])
                    case 16: v = args[0].squareRoot()
                    case 17: v = exp(args[0])
                    case 18: v = log(args[0])
                    case 19: v = sin(toRadians(args[0]))
                    case 20: v = cos(toRadians(args[0]))
                    case 21: v = tan(toRadians(args[0]))
                    case 22: v = toDegrees(asin(args[0]))
                    case 23: v = toDegrees(acos(args[0]))
                    case 24: v = toDegrees(atan(args[0]))
                    case 25: v = toDegrees(atan2(args[0], args[1]))
                    case 26: v = hypot(args[0], args[1])
                    default: return nil
                    }
                    stack.append(v)
                }
            }
            guard stack.count == 1, stack[0].isFinite else { return nil }
            return stack[0]
        }

        /// A relative color (CSS Color 5 §4): the origin in the function's space, each of the four
        /// programs (the model's three channels, then alpha) run over its channels as the function
        /// writes them; the result in that space. A program that gives no value is 0.
        static func relative(
            model: ColorModel,
            origin: (space: ColorSpaceCode, channels: ColorChannels),
            programs: [[ProgramOp]]
        ) -> (space: ColorSpaceCode, channels: ColorChannels) {
            let (space, scale, _) = modelSpace(model)
            let o = convert(origin.channels, from: origin.space, to: space)
            let v = o.values
            let env = [v[0] / scale[0], v[1] / scale[1], v[2] / scale[2], o.alphaValue]
            func channel(_ i: Int) -> Double {
                (i < programs.count ? run(programs[i], env: env) : nil) ?? 0.0
            }
            let out = (0..<3).map { channel($0) * scale[$0] }
            let alpha = clamp(channel(3), 0.0, 1.0)
            return (space, ColorChannels(out[0], out[1], out[2], alpha: alpha))
        }

        /// `relative` for a model's wire code: `nil` for a model this version doesn't know.
        static func relative(
            modelCode: UInt8,
            origin: (space: ColorSpaceCode, channels: ColorChannels),
            programs: [[ProgramOp]]
        ) -> (space: ColorSpaceCode, channels: ColorChannels)? {
            guard let model = ColorModel(code: modelCode) else { return nil }
            return relative(model: model, origin: origin, programs: programs)
        }
    }
}
