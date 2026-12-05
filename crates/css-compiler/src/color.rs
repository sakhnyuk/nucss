//! The color math of CSS Color 4 and 5: conversions between every color space
//! CSS names, gamut mapping (CSS Color 4 §13.2), `color-mix()` (CSS Color 5 §2) and the channel
//! programs of relative colors (CSS Color 5 §4). One implementation for the build and the engine;
//! the Swift and Kotlin painters' own are tested against the vectors it writes
//! (`tests/color_vectors.rs`). No `cssparser`.
//!
//! Numbers are `f64`; the matrices are CSS Color 4's sample code (§18), digits as written there.
#![allow(clippy::excessive_precision)]

use css_schema::{ColorSpace, HueMethod};

/// Three channels and an alpha; a channel may be missing (`none`, a powerless hue).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Channels {
    pub c: [Option<f64>; 3],
    pub alpha: Option<f64>,
}

impl Channels {
    pub fn new(c0: f64, c1: f64, c2: f64, alpha: f64) -> Self {
        Channels {
            c: [Some(c0), Some(c1), Some(c2)],
            alpha: Some(alpha),
        }
    }

    /// The channels with a missing one as 0 (CSS: `none` is 0 where a value is needed).
    pub fn values(&self) -> [f64; 3] {
        self.c.map(|v| v.unwrap_or(0.0))
    }

    pub fn alpha(&self) -> f64 {
        self.alpha.unwrap_or(0.0)
    }
}

type M3 = [[f64; 3]; 3];

fn mul(m: &M3, v: [f64; 3]) -> [f64; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

const SRGB_TO_XYZ: M3 = [
    [0.41239079926595934, 0.357584339383878, 0.1804807884018343],
    [0.21263900587151027, 0.715168678767756, 0.07219231536073371],
    [0.01933081871559182, 0.11919477979462598, 0.9505321522496607],
];
const XYZ_TO_SRGB: M3 = [
    [3.2409699419045226, -1.537383177570094, -0.4986107602930034],
    [-0.9692436362808796, 1.8759675015077202, 0.04155505740717559],
    [
        0.05563007969699366,
        -0.20397695888897652,
        1.0569715142428786,
    ],
];
const P3_TO_XYZ: M3 = [
    [0.4865709486482162, 0.26566769316909306, 0.1982172852343625],
    [0.2289745640697488, 0.6917385218365064, 0.079286914093745],
    [0.0, 0.04511338185890264, 1.043944368900976],
];
const XYZ_TO_P3: M3 = [
    [2.493496911941425, -0.9313836179191239, -0.40271078445071684],
    [
        -0.8294889695615747,
        1.7626640603183463,
        0.023624685841943577,
    ],
    [
        0.03584583024378447,
        -0.07617238926804182,
        0.9568845240076872,
    ],
];
const A98_TO_XYZ: M3 = [
    [0.5766690429101305, 0.1855582379065463, 0.1882286462349947],
    [0.29734497525053605, 0.6273635662554661, 0.07529145849399788],
    [0.02703136138641234, 0.07068885253582723, 0.9913375368376388],
];
const XYZ_TO_A98: M3 = [
    [
        2.0415879038107465,
        -0.5650069742788596,
        -0.34473135077832956,
    ],
    [-0.9692436362808795, 1.8759675015077202, 0.04155505740717557],
    [
        0.013444280632031142,
        -0.11836239223101838,
        1.0151749943912054,
    ],
];
const PROPHOTO_TO_XYZ50: M3 = [
    [0.7977666449006423, 0.13518129740053308, 0.0313477341283922],
    [0.2880748288194013, 0.711835234241873, 0.00008993693872564],
    [0.0, 0.0, 0.8251046025104602],
];
const XYZ50_TO_PROPHOTO: M3 = [
    [
        1.3457868816471583,
        -0.25557208737979464,
        -0.05110186497554526,
    ],
    [-0.5446307051249019, 1.5082477428451468, 0.02052744743642139],
    [0.0, 0.0, 1.2119675456389452],
];
const REC2020_TO_XYZ: M3 = [
    [0.6369580483012914, 0.14461690358620832, 0.1688809751641721],
    [0.2627002120112671, 0.6779980715188708, 0.05930171646986196],
    [0.0, 0.028072693049087428, 1.060985057710791],
];
const XYZ_TO_REC2020: M3 = [
    [1.716651187971268, -0.355670783776392, -0.253366281373660],
    [-0.666684351832489, 1.616481236634939, 0.0157685458139111],
    [0.017639857445311, -0.042770613257809, 0.942103121235474],
];
const D65_TO_D50: M3 = [
    [
        1.0479298208405488,
        0.022946793341019088,
        -0.05019222954313557,
    ],
    [
        0.029627815688159344,
        0.990434484573249,
        -0.01707382502938514,
    ],
    [
        -0.009243058152591178,
        0.015055144896577895,
        0.7518742899580008,
    ],
];
const D50_TO_D65: M3 = [
    [
        0.9554734527042182,
        -0.023098536874261423,
        0.0632593086610217,
    ],
    [
        -0.028369706963208136,
        1.0099954580058226,
        0.021041398966943008,
    ],
    [
        0.012314001688319899,
        -0.020507696433477912,
        1.3303659366080753,
    ],
];
const XYZ_TO_LMS: M3 = [
    [0.8190224379967030, 0.3619062600528904, -0.1288737815209879],
    [0.0329836539323885, 0.9292868615863434, 0.0361446663506424],
    [0.0481771893596242, 0.2642395317527308, 0.6335478284694309],
];
const LMS_TO_OKLAB: M3 = [
    [0.2104542683093140, 0.7936177747023054, -0.0040720430116193],
    [1.9779985324311684, -2.4285922420485799, 0.4505937096174110],
    [0.0259040424655478, 0.7827717124575296, -0.8086757549230774],
];
const OKLAB_TO_LMS: M3 = [
    [1.0, 0.3963377773761749, 0.2158037573099136],
    [1.0, -0.1055613458156586, -0.0638541728258133],
    [1.0, -0.0894841775298119, -1.2914855480194092],
];
const LMS_TO_XYZ: M3 = [
    [1.2268798758459243, -0.5578149944602171, 0.2813910456659647],
    [-0.0405757452148008, 1.1122868032803170, -0.0717110580655164],
    [-0.0763729366746601, -0.4214933324022432, 1.5869240198367816],
];
const D50_WHITE: [f64; 3] = [0.3457 / 0.3585, 1.0, (1.0 - 0.3457 - 0.3585) / 0.3585];

fn srgb_lin(c: f64) -> f64 {
    let a = c.abs();
    if a <= 0.04045 {
        c / 12.92
    } else {
        c.signum() * ((a + 0.055) / 1.055).powf(2.4)
    }
}

fn srgb_gam(c: f64) -> f64 {
    let a = c.abs();
    if a > 0.0031308 {
        c.signum() * (1.055 * a.powf(1.0 / 2.4) - 0.055)
    } else {
        12.92 * c
    }
}

fn a98_lin(c: f64) -> f64 {
    c.signum() * c.abs().powf(563.0 / 256.0)
}

fn a98_gam(c: f64) -> f64 {
    c.signum() * c.abs().powf(256.0 / 563.0)
}

fn prophoto_lin(c: f64) -> f64 {
    let a = c.abs();
    if a <= 16.0 / 512.0 {
        c / 16.0
    } else {
        c.signum() * a.powf(1.8)
    }
}

fn prophoto_gam(c: f64) -> f64 {
    let a = c.abs();
    if a >= 1.0 / 512.0 {
        c.signum() * a.powf(1.0 / 1.8)
    } else {
        16.0 * c
    }
}

const REC_A: f64 = 1.09929682680944;
const REC_B: f64 = 0.018053968510807;

fn rec2020_lin(c: f64) -> f64 {
    let a = c.abs();
    if a < REC_B * 4.5 {
        c / 4.5
    } else {
        c.signum() * ((a + REC_A - 1.0) / REC_A).powf(1.0 / 0.45)
    }
}

fn rec2020_gam(c: f64) -> f64 {
    let a = c.abs();
    if a > REC_B {
        c.signum() * (REC_A * a.powf(0.45) - (REC_A - 1.0))
    } else {
        4.5 * c
    }
}

fn lab_to_xyz50([l, a, b]: [f64; 3]) -> [f64; 3] {
    const K: f64 = 24389.0 / 27.0;
    const E: f64 = 216.0 / 24389.0;
    let f1 = (l + 16.0) / 116.0;
    let f0 = a / 500.0 + f1;
    let f2 = f1 - b / 200.0;
    let x = if f0.powi(3) > E {
        f0.powi(3)
    } else {
        (116.0 * f0 - 16.0) / K
    };
    let y = if l > K * E {
        ((l + 16.0) / 116.0).powi(3)
    } else {
        l / K
    };
    let z = if f2.powi(3) > E {
        f2.powi(3)
    } else {
        (116.0 * f2 - 16.0) / K
    };
    [x * D50_WHITE[0], y * D50_WHITE[1], z * D50_WHITE[2]]
}

fn xyz50_to_lab(xyz: [f64; 3]) -> [f64; 3] {
    const K: f64 = 24389.0 / 27.0;
    const E: f64 = 216.0 / 24389.0;
    let f = |v: f64| {
        if v > E {
            v.cbrt()
        } else {
            (K * v + 16.0) / 116.0
        }
    };
    let [x, y, z] = [
        f(xyz[0] / D50_WHITE[0]),
        f(xyz[1] / D50_WHITE[1]),
        f(xyz[2] / D50_WHITE[2]),
    ];
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}

fn oklab_to_xyz(lab: [f64; 3]) -> [f64; 3] {
    let lms = mul(&OKLAB_TO_LMS, lab).map(|v| v * v * v);
    mul(&LMS_TO_XYZ, lms)
}

fn xyz_to_oklab(xyz: [f64; 3]) -> [f64; 3] {
    let lms = mul(&XYZ_TO_LMS, xyz).map(f64::cbrt);
    mul(&LMS_TO_OKLAB, lms)
}

fn to_polar([l, a, b]: [f64; 3]) -> [f64; 3] {
    let c = (a * a + b * b).sqrt();
    let h = b.atan2(a).to_degrees().rem_euclid(360.0);
    [l, c, h]
}

fn from_polar([l, c, h]: [f64; 3]) -> [f64; 3] {
    let r = h.to_radians();
    [l, c * r.cos(), c * r.sin()]
}

/// HSL (s, l 0–100) from sRGB (0–1).
fn srgb_to_hsl([r, g, b]: [f64; 3]) -> [f64; 3] {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;
    let mut h = 0.0;
    let mut s = 0.0;
    if d != 0.0 {
        s = if l == 0.0 || l == 1.0 {
            0.0
        } else {
            (max - l) / l.min(1.0 - l)
        };
        h = if max == r {
            (g - b) / d + if g < b { 6.0 } else { 0.0 }
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        } * 60.0;
    }
    // A negative saturation (an out-of-gamut color) flips the hue (CSS Color 4 §18).
    if s < 0.0 {
        h += 180.0;
        s = s.abs();
    }
    [h.rem_euclid(360.0), s * 100.0, l * 100.0]
}

fn hsl_to_srgb([h, s, l]: [f64; 3]) -> [f64; 3] {
    let (s, l) = (s / 100.0, l / 100.0);
    let h = h.rem_euclid(360.0);
    let f = |n: f64| {
        let k = (n + h / 30.0) % 12.0;
        let a = s * l.min(1.0 - l);
        l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    [f(0.0), f(8.0), f(4.0)]
}

fn hwb_to_srgb([h, w, b]: [f64; 3]) -> [f64; 3] {
    let (w, b) = (w / 100.0, b / 100.0);
    if w + b >= 1.0 {
        let g = w / (w + b);
        return [g, g, g];
    }
    hsl_to_srgb([h, 100.0, 50.0]).map(|c| c * (1.0 - w - b) + w)
}

fn srgb_to_hwb(rgb: [f64; 3]) -> [f64; 3] {
    let h = srgb_to_hsl(rgb)[0];
    let w = rgb[0].min(rgb[1]).min(rgb[2]);
    let b = 1.0 - rgb[0].max(rgb[1]).max(rgb[2]);
    [h, w * 100.0, b * 100.0]
}

/// The channels of `space` as XYZ D65.
pub fn to_xyz(space: ColorSpace, c: [f64; 3]) -> [f64; 3] {
    match space {
        ColorSpace::Srgb => mul(&SRGB_TO_XYZ, c.map(srgb_lin)),
        ColorSpace::SrgbLinear => mul(&SRGB_TO_XYZ, c),
        ColorSpace::DisplayP3 => mul(&P3_TO_XYZ, c.map(srgb_lin)),
        ColorSpace::A98Rgb => mul(&A98_TO_XYZ, c.map(a98_lin)),
        ColorSpace::ProphotoRgb => mul(&D50_TO_D65, mul(&PROPHOTO_TO_XYZ50, c.map(prophoto_lin))),
        ColorSpace::Rec2020 => mul(&REC2020_TO_XYZ, c.map(rec2020_lin)),
        ColorSpace::XyzD50 => mul(&D50_TO_D65, c),
        ColorSpace::Lab => mul(&D50_TO_D65, lab_to_xyz50(c)),
        ColorSpace::Lch => mul(&D50_TO_D65, lab_to_xyz50(from_polar(c))),
        ColorSpace::Oklab => oklab_to_xyz(c),
        ColorSpace::Oklch => oklab_to_xyz(from_polar(c)),
        ColorSpace::Hsl => mul(&SRGB_TO_XYZ, hsl_to_srgb(c).map(srgb_lin)),
        ColorSpace::Hwb => mul(&SRGB_TO_XYZ, hwb_to_srgb(c).map(srgb_lin)),
        // XYZ D65, and a space a newer peer knows (never built here).
        _ => c,
    }
}

/// XYZ D65 as the channels of `space`.
pub fn from_xyz(space: ColorSpace, xyz: [f64; 3]) -> [f64; 3] {
    match space {
        ColorSpace::Srgb => mul(&XYZ_TO_SRGB, xyz).map(srgb_gam),
        ColorSpace::SrgbLinear => mul(&XYZ_TO_SRGB, xyz),
        ColorSpace::DisplayP3 => mul(&XYZ_TO_P3, xyz).map(srgb_gam),
        ColorSpace::A98Rgb => mul(&XYZ_TO_A98, xyz).map(a98_gam),
        ColorSpace::ProphotoRgb => mul(&XYZ50_TO_PROPHOTO, mul(&D65_TO_D50, xyz)).map(prophoto_gam),
        ColorSpace::Rec2020 => mul(&XYZ_TO_REC2020, xyz).map(rec2020_gam),
        ColorSpace::XyzD50 => mul(&D65_TO_D50, xyz),
        ColorSpace::Lab => xyz50_to_lab(mul(&D65_TO_D50, xyz)),
        ColorSpace::Lch => to_polar(xyz50_to_lab(mul(&D65_TO_D50, xyz))),
        ColorSpace::Oklab => xyz_to_oklab(xyz),
        ColorSpace::Oklch => to_polar(xyz_to_oklab(xyz)),
        ColorSpace::Hsl => srgb_to_hsl(mul(&XYZ_TO_SRGB, xyz).map(srgb_gam)),
        ColorSpace::Hwb => srgb_to_hwb(mul(&XYZ_TO_SRGB, xyz).map(srgb_gam)),
        _ => xyz,
    }
}

/// Converts channels between spaces; a powerless hue of the result is missing (CSS Color 4
/// §4.4: an achromatic color's hue).
pub fn convert(from: ColorSpace, to: ColorSpace, c: Channels) -> Channels {
    if from == to {
        return c;
    }
    let out = from_xyz(to, to_xyz(from, c.values()));
    let mut ch = Channels {
        c: out.map(Some),
        alpha: c.alpha,
    };
    if let Some(h) = hue_index(to) {
        let chroma = match to {
            ColorSpace::Hsl => out[1],
            ColorSpace::Hwb => 100.0 - out[1] - out[2],
            ColorSpace::Lch => out[1],
            _ => out[1] * 100.0,
        };
        if chroma.abs() < 1e-4 * if to == ColorSpace::Lch { 100.0 } else { 1.0 } {
            ch.c[h] = None;
        }
    }
    ch
}

/// The index of the hue channel of a polar space.
pub fn hue_index(space: ColorSpace) -> Option<usize> {
    match space {
        ColorSpace::Hsl | ColorSpace::Hwb => Some(0),
        ColorSpace::Lch | ColorSpace::Oklch => Some(2),
        _ => None,
    }
}

/// Whether sRGB channels (0–1) are inside the gamut, with CSS's tolerance for rounding.
fn in_unit(c: [f64; 3]) -> bool {
    c.iter().all(|v| (-1e-5..=1.0 + 1e-5).contains(v))
}

/// The ΔE of OKLab (CSS Color 4 §13.1.3).
fn delta_eok(a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// CSS Color 4 §13.2's gamut mapping into `dest` (an RGB space): chroma reduced in OKLCh until
/// the clipped color is within a just-noticeable difference. The result's channels are in
/// `dest`, 0–1.
pub fn gamut_map(xyz: [f64; 3], dest: ColorSpace) -> [f64; 3] {
    const JND: f64 = 0.02;
    const EPS: f64 = 0.0001;
    let clip = |c: [f64; 3]| c.map(|v| v.clamp(0.0, 1.0));
    let direct = from_xyz(dest, xyz);
    if in_unit(direct) {
        return clip(direct);
    }
    let origin = to_polar(xyz_to_oklab(xyz));
    if origin[0] >= 1.0 {
        return [1.0; 3];
    }
    if origin[0] <= 0.0 {
        return [0.0; 3];
    }
    let in_dest = |lch: [f64; 3]| in_unit(from_xyz(dest, oklab_to_xyz(from_polar(lch))));
    let clipped_of = |lch: [f64; 3]| clip(from_xyz(dest, oklab_to_xyz(from_polar(lch))));
    let oklab_of = |c: [f64; 3]| xyz_to_oklab(to_xyz(dest, c));
    let mut clipped = clipped_of(origin);
    if delta_eok(oklab_of(clipped), from_polar(origin)) < JND {
        return clipped;
    }
    let (mut min, mut max) = (0.0, origin[1]);
    let mut min_in = true;
    while max - min > EPS {
        let chroma = (min + max) / 2.0;
        let current = [origin[0], chroma, origin[2]];
        if min_in && in_dest(current) {
            min = chroma;
            continue;
        }
        clipped = clipped_of(current);
        let e = delta_eok(oklab_of(clipped), from_polar(current));
        if e < JND {
            if JND - e < EPS {
                return clipped;
            }
            min_in = false;
            min = chroma;
        } else {
            max = chroma;
        }
    }
    clipped
}

/// What a computed color is on the wire: sRGB 8-bit when it fits sRGB, else display-p3 mapped
/// into its gamut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wire {
    Rgba([u8; 4]),
    P3([f64; 4]),
}

/// The wire form of a color of `space`.
pub fn to_wire(space: ColorSpace, c: Channels) -> Wire {
    let a = c.alpha().clamp(0.0, 1.0);
    let xyz = to_xyz(space, c.values());
    let srgb = from_xyz(ColorSpace::Srgb, xyz);
    // Snapped to a millionth first: `90.49999999` from float noise is the `90.5` CSS means,
    // which rounds up, as browsers serialize it.
    let u8_of = |v: f64| ((v.clamp(0.0, 1.0) * 255.0 * 1e6).round() / 1e6).round() as u8;
    // Within half a step of 8 bits of sRGB: an sRGB color (authored values are rounded).
    if srgb
        .iter()
        .all(|v| (-0.5 / 255.0..=1.0 + 0.5 / 255.0).contains(v))
    {
        return Wire::Rgba([u8_of(srgb[0]), u8_of(srgb[1]), u8_of(srgb[2]), u8_of(a)]);
    }
    let p3 = gamut_map(xyz, ColorSpace::DisplayP3);
    Wire::P3([p3[0], p3[1], p3[2], a])
}

/// sRGB 8-bit as channels.
pub fn srgb8(r: u8, g: u8, b: u8, a: u8) -> Channels {
    let f = |v: u8| f64::from(v) / 255.0;
    Channels::new(f(r), f(g), f(b), f(a))
}

/// display-p3 0–1 as channels.
pub fn p3(c: [f64; 4]) -> Channels {
    Channels::new(c[0], c[1], c[2], c[3])
}

/// `color-mix()` of two colors in `space` (CSS Color 5 §2): `share` is `b`'s, 0–1, and `alpha`
/// the multiplier of shares that add up to less than 100%. Premultiplied; hues by `hue`.
pub fn mix(
    space: ColorSpace,
    hue: HueMethod,
    a: (ColorSpace, Channels),
    b: (ColorSpace, Channels),
    share: f64,
    alpha_mult: f64,
) -> Channels {
    let mut ca = convert(a.0, space, a.1);
    let mut cb = convert(b.0, space, b.1);
    // A missing component takes the other color's (CSS Color 4 §12.2).
    for i in 0..3 {
        match (ca.c[i], cb.c[i]) {
            (None, Some(v)) => ca.c[i] = Some(v),
            (Some(v), None) => cb.c[i] = Some(v),
            _ => {}
        }
    }
    match (ca.alpha, cb.alpha) {
        (None, Some(v)) => ca.alpha = Some(v),
        (Some(v), None) => cb.alpha = Some(v),
        _ => {}
    }
    let h = hue_index(space);
    if let (Some(i), Some(x), Some(y)) = (h, ca.c[h.unwrap_or(0)], cb.c[h.unwrap_or(0)]) {
        let (x, y) = fix_hues(x, y, hue);
        ca.c[i] = Some(x);
        cb.c[i] = Some(y);
    }
    let (aa, ab) = (ca.alpha(), cb.alpha());
    let t = share;
    let alpha = aa * (1.0 - t) + ab * t;
    let mut out = [None; 3];
    for i in 0..3 {
        let (x, y) = match (ca.c[i], cb.c[i]) {
            (Some(x), Some(y)) => (x, y),
            _ => continue,
        };
        out[i] = Some(if Some(i) == h {
            (x * (1.0 - t) + y * t).rem_euclid(360.0)
        } else if alpha == 0.0 {
            x * (1.0 - t) + y * t
        } else {
            (x * aa * (1.0 - t) + y * ab * t) / alpha
        });
    }
    Channels {
        c: out,
        alpha: Some(alpha * alpha_mult),
    }
}

/// Two hues adjusted for interpolation by `method` (CSS Color 4 §12.4).
pub fn fix_hues(a: f64, b: f64, method: HueMethod) -> (f64, f64) {
    let (a, mut b) = (a.rem_euclid(360.0), b.rem_euclid(360.0));
    let d = b - a;
    match method {
        HueMethod::Longer => {
            if (0.0..180.0).contains(&d) && d != 0.0 {
                b -= 360.0;
            } else if (-180.0..=0.0).contains(&d) && d != 0.0 {
                b += 360.0;
            }
        }
        HueMethod::Increasing => {
            if d < 0.0 {
                b += 360.0;
            }
        }
        HueMethod::Decreasing => {
            if d > 0.0 {
                b -= 360.0;
            }
        }
        // Shorter, and a method this version doesn't know.
        _ => {
            if d > 180.0 {
                b -= 360.0;
            } else if d < -180.0 {
                b += 360.0;
            }
        }
    }
    (a, b)
}

/// The space of a relative color's function and the factor of its channels' percentages:
/// `rgb()` 0–255, `hsl()`/`hwb()` 0–100 with the hue in degrees, `lab()` `l` 0–100 and `a`/`b`
/// of ±125, `lch()` `c` of 150, `oklab()` `l` 0–1 and `a`/`b` of ±0.4, `oklch()` `c` of 0.4,
/// `color()` 0–1.
pub fn model_space(model: css_schema::ColorModel) -> Option<(ColorSpace, [f64; 3], [f64; 3])> {
    use css_schema::ColorModel as M;
    // (space, scale from the function's channel to the space's, percent of each channel)
    Some(match model {
        M::Rgb => (ColorSpace::Srgb, [1.0 / 255.0; 3], [255.0; 3]),
        M::Hsl => (ColorSpace::Hsl, [1.0; 3], [1.0, 1.0, 1.0]),
        M::Hwb => (ColorSpace::Hwb, [1.0; 3], [1.0, 1.0, 1.0]),
        M::Lab => (ColorSpace::Lab, [1.0; 3], [1.0, 1.25, 1.25]),
        M::Lch => (ColorSpace::Lch, [1.0; 3], [1.0, 1.5, 1.0]),
        M::Oklab => (ColorSpace::Oklab, [1.0; 3], [0.01, 0.004, 0.004]),
        M::Oklch => (ColorSpace::Oklch, [1.0; 3], [0.01, 0.004, 1.0]),
        M::Color(s) => (s, [1.0; 3], [0.01; 3]),
        M::Unknown(_) => return None,
    })
}

/// Runs a channel program (CSS Color 5 §4.1) over the origin's channels `env` (the three of
/// the function, then alpha): the channel, or `None` for a program that doesn't end with one
/// finite value.
pub fn run(program: &[css_schema::ChannelOp], env: [f64; 4]) -> Option<f64> {
    use css_schema::{ChannelFn as F, ChannelOp};
    let mut stack: Vec<f64> = Vec::with_capacity(4);
    for op in program {
        match *op {
            ChannelOp::Channel(i) => stack.push(*env.get(usize::from(i))?),
            ChannelOp::Number(v) => stack.push(f64::from(v.0)),
            ChannelOp::Apply(f) => {
                let n = f.arity();
                if stack.len() < n {
                    return None;
                }
                let args = stack.split_off(stack.len() - n);
                let deg = |v: f64| v.to_radians();
                let v = match (f, args.as_slice()) {
                    (F::Add, [a, b]) => a + b,
                    (F::Sub, [a, b]) => a - b,
                    (F::Mul, [a, b]) => a * b,
                    (F::Div, [a, b]) => a / b,
                    (F::Min, [a, b]) => a.min(*b),
                    (F::Max, [a, b]) => a.max(*b),
                    (F::Clamp, [lo, v, hi]) => v.max(*lo).min(*hi),
                    (F::Abs, [a]) => a.abs(),
                    (F::Sign, [a]) => {
                        if *a == 0.0 {
                            0.0
                        } else {
                            a.signum()
                        }
                    }
                    (F::Neg, [a]) => -a,
                    (F::Round, [a, s]) => (a / s).round() * s,
                    // CSS's `mod()` takes the sign of the divisor.
                    (F::Mod, [a, b]) => a - b * (a / b).floor(),
                    (F::Rem, [a, b]) => a % b,
                    (F::Pow, [a, b]) => a.powf(*b),
                    (F::Sqrt, [a]) => a.sqrt(),
                    (F::Exp, [a]) => a.exp(),
                    (F::Log, [a]) => a.ln(),
                    (F::Sin, [a]) => deg(*a).sin(),
                    (F::Cos, [a]) => deg(*a).cos(),
                    (F::Tan, [a]) => deg(*a).tan(),
                    (F::Asin, [a]) => a.asin().to_degrees(),
                    (F::Acos, [a]) => a.acos().to_degrees(),
                    (F::Atan, [a]) => a.atan().to_degrees(),
                    (F::Atan2, [a, b]) => a.atan2(*b).to_degrees(),
                    (F::Hypot, [a, b]) => a.hypot(*b),
                    _ => return None,
                };
                stack.push(v);
            }
        }
    }
    match stack.as_slice() {
        [v] if v.is_finite() => Some(*v),
        _ => None,
    }
}

/// A relative color (CSS Color 5 §4): the origin in the function's space, each program run over
/// its channels (as the function writes them), the result in that space.
pub fn relative(
    model: css_schema::ColorModel,
    origin: (ColorSpace, Channels),
    programs: &[Vec<css_schema::ChannelOp>; 4],
) -> Option<(ColorSpace, Channels)> {
    let (space, scale, _) = model_space(model)?;
    let o = convert(origin.0, space, origin.1);
    let v = o.values();
    let env = [v[0] / scale[0], v[1] / scale[1], v[2] / scale[2], o.alpha()];
    let mut out = [0.0; 3];
    for i in 0..3 {
        out[i] = run(&programs[i], env).unwrap_or(0.0) * scale[i];
    }
    let alpha = run(&programs[3], env).unwrap_or(0.0).clamp(0.0, 1.0);
    Some((space, Channels::new(out[0], out[1], out[2], alpha)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f64; 3], b: [f64; 3], eps: f64) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < eps)
    }

    #[test]
    fn conversions_match_css_color_4() {
        // `oklch(62.8% 0.2577 29.23)` is sRGB red (CSS Color 4's sample values).
        let red = from_xyz(ColorSpace::Oklch, to_xyz(ColorSpace::Srgb, [1.0, 0.0, 0.0]));
        assert!(close(red, [0.6279, 0.2577, 29.23], 0.01), "{red:?}");
        let lab = from_xyz(ColorSpace::Lab, to_xyz(ColorSpace::Srgb, [1.0, 0.0, 0.0]));
        assert!(close(lab, [54.29, 80.80, 69.89], 0.05), "{lab:?}");
        let p3 = from_xyz(
            ColorSpace::DisplayP3,
            to_xyz(ColorSpace::Srgb, [1.0, 0.0, 0.0]),
        );
        assert!(close(p3, [0.9175, 0.2003, 0.1386], 1e-3), "{p3:?}");
        for space in [
            ColorSpace::SrgbLinear,
            ColorSpace::A98Rgb,
            ColorSpace::ProphotoRgb,
            ColorSpace::Rec2020,
            ColorSpace::XyzD50,
            ColorSpace::Lab,
            ColorSpace::Lch,
            ColorSpace::Oklab,
            ColorSpace::Oklch,
            ColorSpace::Hsl,
            ColorSpace::Hwb,
        ] {
            let c = [0.2, 0.5, 0.7];
            let back = from_xyz(
                ColorSpace::Srgb,
                to_xyz(space, from_xyz(space, to_xyz(ColorSpace::Srgb, c))),
            );
            assert!(close(back, c, 1e-6), "{space:?}: {back:?}");
        }
    }

    #[test]
    fn colors_outside_srgb_go_as_p3() {
        assert_eq!(
            to_wire(ColorSpace::Srgb, srgb8(255, 0, 0, 255)),
            Wire::Rgba([255, 0, 0, 255])
        );
        // P3's red is outside sRGB: it stays P3 red.
        let Wire::P3(c) = to_wire(ColorSpace::DisplayP3, Channels::new(1.0, 0.0, 0.0, 1.0)) else {
            panic!("p3")
        };
        assert!(close([c[0], c[1], c[2]], [1.0, 0.0, 0.0], 1e-6));
        // An oklch of a chroma no screen has is mapped into P3: its lightness and hue kept.
        let Wire::P3(c) = to_wire(ColorSpace::Oklch, Channels::new(0.7, 0.4, 150.0, 1.0)) else {
            panic!("p3")
        };
        assert!(c[..3].iter().all(|v| (0.0..=1.0).contains(v)), "{c:?}");
        let lch = from_xyz(
            ColorSpace::Oklch,
            to_xyz(ColorSpace::DisplayP3, [c[0], c[1], c[2]]),
        );
        assert!(
            (lch[0] - 0.7).abs() < 0.03 && (lch[2] - 150.0).abs() < 5.0,
            "{lch:?}"
        );
    }

    #[test]
    fn mixing_is_premultiplied_with_hue_methods() {
        // Half of red and transparent is red at half alpha, not a dark red.
        let m = mix(
            ColorSpace::Srgb,
            HueMethod::Shorter,
            (ColorSpace::Srgb, srgb8(255, 0, 0, 255)),
            (ColorSpace::Srgb, srgb8(0, 0, 0, 0)),
            0.5,
            1.0,
        );
        assert!(close(m.values(), [1.0, 0.0, 0.0], 1e-9) && (m.alpha() - 0.5).abs() < 1e-9);
        assert_eq!(fix_hues(10.0, 350.0, HueMethod::Shorter), (10.0, -10.0));
        assert_eq!(fix_hues(10.0, 350.0, HueMethod::Longer), (10.0, 350.0));
        assert_eq!(fix_hues(350.0, 10.0, HueMethod::Increasing), (350.0, 370.0));
        assert_eq!(fix_hues(10.0, 350.0, HueMethod::Decreasing), (10.0, -10.0));
        // An achromatic color's hue is missing: the other's is taken.
        let gray = convert(
            ColorSpace::Srgb,
            ColorSpace::Oklch,
            srgb8(128, 128, 128, 255),
        );
        assert_eq!(gray.c[2], None);
    }
}
