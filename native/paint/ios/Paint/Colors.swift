// Color values on UIKit: roles as dynamic system colors, `ColorSet` per appearance, `color-mix()`
// and relative colors evaluated with `ColorMath`, display-p3.

internal import UIKit

extension CssPaint {
    enum ColorRoles {
        /// `ColorRole` code → dynamic system color.
        static func color(_ code: UInt16) -> UIColor? {
            switch code {
            case 0: .label
            case 1: .secondaryLabel
            case 2: .tertiaryLabel
            case 3: .quaternaryLabel
            case 4: .placeholderText
            case 5: .link
            case 6: .tintColor
            case 7: .separator
            case 8: .systemBackground
            case 9: .secondarySystemBackground
            case 10: .tertiarySystemBackground
            case 11: .systemGroupedBackground
            case 12: .secondarySystemGroupedBackground
            case 13: .systemFill
            case 14: .secondarySystemFill
            case 15: .systemRed
            case 16: .systemOrange
            case 17: .systemYellow
            case 18: .systemGreen
            case 19: .systemTeal
            case 20: .systemBlue
            case 21: .systemIndigo
            case 22: .systemPurple
            case 23: .systemPink
            case 24: .systemGray
            // `on-accent`: text on the tint, as UIKit's filled button draws it.
            case 25: .white
            default: nil
            }
        }

        nonisolated(unsafe) private static var rgbaCache: [UInt32: UIColor] = [:]
        private static let rgbaCacheLimit = 256

        /// Cached sRGB `UIColor` for `.rgba` wire values (main thread only; `.p3` stays uncached).
        static func rgbaColor(r: UInt8, g: UInt8, b: UInt8, a: UInt8) -> UIColor {
            guard Thread.isMainThread else {
                return UIColor(red: CGFloat(r) / 255, green: CGFloat(g) / 255, blue: CGFloat(b) / 255, alpha: CGFloat(a) / 255)
            }
            let key = (UInt32(r) << 24) | (UInt32(g) << 16) | (UInt32(b) << 8) | UInt32(a)
            if let cached = rgbaCache[key] { return cached }
            if rgbaCache.count >= rgbaCacheLimit { rgbaCache.removeAll(keepingCapacity: true) }
            let c = UIColor(red: CGFloat(r) / 255, green: CGFloat(g) / 255, blue: CGFloat(b) / 255, alpha: CGFloat(a) / 255)
            rgbaCache[key] = c
            return c
        }

        /// A color style value; `nil` for `null` (platform default) or an unknown role. A
        /// `ColorSet` is one dynamic color: it picks its entry by the traits it is drawn with, in
        /// the same pass as the system colors, so a theme switch never waits for the engine. A
        /// color outside sRGB is display-p3; a `Mix` or a `From` is a dynamic color too, evaluated
        /// whenever UIKit resolves it from its operands resolved with the same traits.
        static func color(_ v: StyleValue) -> UIColor? {
            switch v {
            case .rgba(let r, let g, let b, let a):
                rgbaColor(r: r, g: g, b: b, a: a)
            case .p3(let r, let g, let b, let a):
                UIColor(displayP3Red: CGFloat(r), green: CGFloat(g), blue: CGFloat(b), alpha: CGFloat(a))
            case .colorRole(let code): color(code)
            case .colorSet(let entries):
                UIColor { traits in
                    let picked = ColorSetEntry.pick(entries, scheme: scheme(traits), contrast: contrast(traits))
                    return (color(picked) ?? .clear).resolvedColor(with: traits)
                }
            case .mix, .from:
                UIColor { traits in ColorExpressions.resolve(v, traits: traits) ?? .clear }
            default: nil
            }
        }

        /// The `ColorSet` scheme code of traits: `dark` 1, anything else `light` 0.
        static func scheme(_ traits: UITraitCollection) -> UInt8 {
            traits.userInterfaceStyle == .dark ? ColorSetEntry.dark : ColorSetEntry.light
        }

        /// The `ColorSet` contrast code of traits: Increase Contrast is `more`; iOS has no `less`.
        static func contrast(_ traits: UITraitCollection) -> UInt8 {
            traits.accessibilityContrast == .high ? ColorSetEntry.more : ColorSetEntry.noPreference
        }

        private static let lightNormalTraits = UITraitCollection(traitsFrom: [
            UITraitCollection(userInterfaceStyle: .light),
            UITraitCollection(accessibilityContrast: .normal),
        ])
        private static let darkNormalTraits = UITraitCollection(traitsFrom: [
            UITraitCollection(userInterfaceStyle: .dark),
            UITraitCollection(accessibilityContrast: .normal),
        ])
        private static let lightHighTraits = UITraitCollection(traitsFrom: [
            UITraitCollection(userInterfaceStyle: .light),
            UITraitCollection(accessibilityContrast: .high),
        ])

        /// Whether a `UIColor` (e.g. captured from the platform) resolves differently across traits.
        static func isDynamic(_ color: UIColor) -> Bool {
            let light = color.resolvedColor(with: lightNormalTraits)
            if light !== color { return true }
            return color.resolvedColor(with: darkNormalTraits) != light || color.resolvedColor(with: lightHighTraits) != light
        }
    }

    /// `Mix` and `From`, evaluated by the host with the color library the engine uses
    /// (`ColorMath`): each operand resolved under the traits being drawn — a role as UIKit
    /// resolves it, read in extended sRGB — the expression computed in its space, and the result
    /// back to sRGB, or display-p3 mapped into its gamut where it leaves sRGB.
    enum ColorExpressions {
        /// The color an expression (or any color value) is under `traits`; `nil` for an unknown role.
        static func resolve(_ v: StyleValue, traits: UITraitCollection) -> UIColor? {
            guard let (space, c) = channels(v, traits: traits) else { return nil }
            switch ColorMath.toWire(space, c) {
            case .rgba(let r, let g, let b, let a):
                return UIColor(red: CGFloat(r) / 255, green: CGFloat(g) / 255, blue: CGFloat(b) / 255, alpha: CGFloat(a) / 255)
            case .p3(let r, let g, let b, let a):
                return UIColor(displayP3Red: CGFloat(r), green: CGFloat(g), blue: CGFloat(b), alpha: CGFloat(a))
            }
        }

        /// A color value's channels under `traits`, in the space it is in.
        static func channels(_ v: StyleValue, traits: UITraitCollection) -> (space: ColorSpaceCode, channels: ColorChannels)? {
            switch v {
            case .rgba(let r, let g, let b, let a):
                return (.srgb, ColorMath.srgb8(r, g, b, a))
            case .p3(let r, let g, let b, let a):
                return (.displayP3, ColorMath.p3(Double(r), Double(g), Double(b), Double(a)))
            case .colorRole(let code):
                return ColorRoles.color(code).flatMap { components($0.resolvedColor(with: traits)) }
            case .colorSet(let entries):
                // Never an operand on the wire; read as the set's color under the same traits.
                let picked = ColorSetEntry.pick(entries, scheme: ColorRoles.scheme(traits), contrast: ColorRoles.contrast(traits))
                return channels(picked, traits: traits)
            case .mix(let m):
                guard let a = channels(m.a, traits: traits), let b = channels(m.b, traits: traits) else { return nil }
                let space = ColorSpaceCode.fromWire(m.space)
                let out = ColorMath.mix(space: space, hue: HueMethod.fromWire(m.hue), a: a, b: b,
                                        share: Double(m.share), alphaMultiplier: Double(m.alpha))
                return (space, out)
            case .from(let f):
                guard let origin = channels(f.origin, traits: traits) else { return nil }
                return ColorMath.relative(modelCode: f.model, origin: origin, programs: f.channels.map { $0.map(program) })
            default:
                return nil
            }
        }

        /// A resolved UIKit color in extended sRGB (a wide-gamut system color leaves 0–1).
        static func components(_ c: UIColor) -> (space: ColorSpaceCode, channels: ColorChannels)? {
            var r: CGFloat = 0, g: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
            if c.getRed(&r, green: &g, blue: &b, alpha: &a) {
                return (.srgb, ColorChannels(Double(r), Double(g), Double(b), alpha: Double(a)))
            }
            guard let space = CGColorSpace(name: CGColorSpace.extendedSRGB),
                  let x = c.cgColor.converted(to: space, intent: .defaultIntent, options: nil),
                  let p = x.components, p.count == 4 else { return nil }
            return (.srgb, ColorChannels(Double(p[0]), Double(p[1]), Double(p[2]), alpha: Double(p[3])))
        }

        /// The reader's channel instruction as the library's program op.
        static func program(_ i: ChannelInstruction) -> ProgramOp {
            switch i {
            case .channel(let n): .channel(n)
            case .number(let v): .number(v)
            case .apply(let op): .op(op.rawValue)
            }
        }
    }

    enum ColorSchemes {
        /// `color-scheme` (`CssColorScheme`): `light`, `dark`; `follow` is the parent's
        /// (`.unspecified`: the window's preference, which this package doesn't keep); `nil` for `null` (the view's own) or an unknown code.
        static func style(_ v: StyleValue) -> UIUserInterfaceStyle? {
            guard case .keyword(let k) = v else { return nil }
            switch CssColorScheme(rawValue: k) {
            case .light?: return .light
            case .dark?: return .dark
            case .follow?: return .unspecified
            case nil: return nil
            }
        }
    }

    enum TextStyles {
        /// `TextStyle` code → UIKit text style.
        static func style(_ code: UInt16) -> UIFont.TextStyle? {
            switch code {
            case 0: .largeTitle
            case 1: .title1
            case 2: .title2
            case 3: .title3
            case 4: .headline
            case 5: .subheadline
            case 6: .body
            case 7: .callout
            case 8: .footnote
            case 9: .caption1
            case 10: .caption2
            default: nil
            }
        }
    }
}
