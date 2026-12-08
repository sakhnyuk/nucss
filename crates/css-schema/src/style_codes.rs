//! The keyword codes of the visual and behaviour styles: what a host gets in `Keyword` values and inside the new value forms. Every enumeration is open: a
//! code this version doesn't know is `Unknown`, which a host ignores.

code_enum! {
    /// `overflow-x`, `overflow-y` use [`crate::Overflow`]; `visibility`. A host never
    /// gets `collapse`: the core sends it as `hidden`.
    pub enum Visibility: u16 {
        Visible = 0 => "visible",
        Hidden = 1 => "hidden",
        Collapse = 2 => "collapse",
    }
}

code_enum! {
    /// `pointer-events`.
    pub enum PointerEvents: u16 {
        Auto = 0 => "auto",
        None = 1 => "none",
    }
}

code_enum! {
    /// `user-select`. A host gets the used value: `none`, `text` or `all`; `auto` and
    /// `contain` are the core's.
    pub enum UserSelect: u16 {
        None = 0 => "none",
        Text = 1 => "text",
        All = 2 => "all",
        Auto = 3 => "auto",
        Contain = 4 => "contain",
    }
}

code_enum! {
    /// `overscroll-behavior-x`, `-y`.
    pub enum OverscrollBehavior: u16 {
        Auto = 0 => "auto",
        Contain = 1 => "contain",
        None = 2 => "none",
    }
}

code_enum! {
    /// `border-*-style` and `outline-style`. A host gets a border side's style
    /// only while its width isn't 0 — `none` and `hidden` make it 0 — and `auto` only in
    /// `outline-style`.
    pub enum LineStyle: u16 {
        Solid = 0 => "solid",
        Dashed = 1 => "dashed",
        Dotted = 2 => "dotted",
        Double = 3 => "double",
        Groove = 4 => "groove",
        Ridge = 5 => "ridge",
        Inset = 6 => "inset",
        Outset = 7 => "outset",
        None = 8 => "none",
        Hidden = 9 => "hidden",
        /// The platform's focus ring (`outline-style` only).
        Auto = 10 => "auto",
    }
}

code_enum! {
    /// `mix-blend-mode` and the blend of a background layer (CSS Compositing 1).
    pub enum BlendMode: u16 {
        Normal = 0 => "normal",
        Multiply = 1 => "multiply",
        Screen = 2 => "screen",
        Overlay = 3 => "overlay",
        Darken = 4 => "darken",
        Lighten = 5 => "lighten",
        ColorDodge = 6 => "color-dodge",
        ColorBurn = 7 => "color-burn",
        HardLight = 8 => "hard-light",
        SoftLight = 9 => "soft-light",
        Difference = 10 => "difference",
        Exclusion = 11 => "exclusion",
        Hue = 12 => "hue",
        Saturation = 13 => "saturation",
        Color = 14 => "color",
        Luminosity = 15 => "luminosity",
        PlusLighter = 16 => "plus-lighter",
    }
}

code_enum! {
    /// `backface-visibility`.
    pub enum BackfaceVisibility: u16 {
        Visible = 0 => "visible",
        Hidden = 1 => "hidden",
    }
}

code_enum! {
    /// `transform-style`: a host gets the used value (CSS's grouping rule applied).
    pub enum TransformStyle: u16 {
        Flat = 0 => "flat",
        Preserve3d = 1 => "preserve-3d",
    }
}

code_enum! {
    /// `object-fit`.
    pub enum ObjectFit: u16 {
        Fill = 0 => "fill",
        Contain = 1 => "contain",
        Cover = 2 => "cover",
        None = 3 => "none",
        ScaleDown = 4 => "scale-down",
    }
}

code_enum! {
    /// `text-wrap-mode`.
    pub enum TextWrapMode: u16 {
        Wrap = 0 => "wrap",
        Nowrap = 1 => "nowrap",
    }
}

code_enum! {
    /// `white-space-collapse`. The core processes the text by it; a host gets only
    /// `break-spaces`, whose preserved spaces don't hang at the end of a line.
    pub enum WhiteSpaceCollapse: u16 {
        Collapse = 0 => "collapse",
        Preserve = 1 => "preserve",
        PreserveBreaks = 2 => "preserve-breaks",
        PreserveSpaces = 3 => "preserve-spaces",
        BreakSpaces = 4 => "break-spaces",
    }
}

code_enum! {
    /// `text-wrap-style`.
    pub enum TextWrapStyle: u16 {
        Auto = 0 => "auto",
        Balance = 1 => "balance",
        Pretty = 2 => "pretty",
        Stable = 3 => "stable",
    }
}

code_enum! {
    /// `text-overflow`.
    pub enum TextOverflow: u16 {
        Clip = 0 => "clip",
        Ellipsis = 1 => "ellipsis",
    }
}

code_enum! {
    /// `text-underline-position`.
    pub enum TextUnderlinePosition: u16 {
        Auto = 0 => "auto",
        Under = 1 => "under",
    }
}

code_enum! {
    /// `font-variant-caps`.
    pub enum FontVariantCaps: u16 {
        Normal = 0 => "normal",
        SmallCaps = 1 => "small-caps",
        AllSmallCaps = 2 => "all-small-caps",
        PetiteCaps = 3 => "petite-caps",
        AllPetiteCaps = 4 => "all-petite-caps",
        Unicase = 5 => "unicase",
        TitlingCaps = 6 => "titling-caps",
    }
}

code_enum! {
    /// `font-variant-position`.
    pub enum FontVariantPosition: u16 {
        Normal = 0 => "normal",
        Sub = 1 => "sub",
        Super = 2 => "super",
    }
}

code_enum! {
    /// `font-optical-sizing`.
    pub enum FontOpticalSizing: u16 {
        Auto = 0 => "auto",
        None = 1 => "none",
    }
}

code_enum! {
    /// `font-kerning`.
    pub enum FontKerning: u16 {
        Auto = 0 => "auto",
        Normal = 1 => "normal",
        None = 2 => "none",
    }
}

code_enum! {
    /// The keywords of `vertical-align` on a run; a length is a `Number`.
    pub enum VerticalAlign: u16 {
        Baseline = 0 => "baseline",
        Sub = 1 => "sub",
        Super = 2 => "super",
        TextTop = 3 => "text-top",
        TextBottom = 4 => "text-bottom",
        Middle = 5 => "middle",
        Top = 6 => "top",
        Bottom = 7 => "bottom",
    }
}

code_enum! {
    /// `cursor` (Р-П9): what a hovering pointer shows over the view. A host maps each to the
    /// nearest pointer shape of its platform, else `default`.
    pub enum Cursor: u16 {
        Auto = 0 => "auto",
        Default = 1 => "default",
        Pointer = 2 => "pointer",
        Text = 3 => "text",
        None = 4 => "none",
        VerticalText = 5 => "vertical-text",
        Crosshair = 6 => "crosshair",
        Move = 7 => "move",
        Grab = 8 => "grab",
        Grabbing = 9 => "grabbing",
        NotAllowed = 10 => "not-allowed",
        Wait = 11 => "wait",
        Progress = 12 => "progress",
        Help = 13 => "help",
        ContextMenu = 14 => "context-menu",
        Cell = 15 => "cell",
        Copy = 16 => "copy",
        Alias = 17 => "alias",
        ZoomIn = 18 => "zoom-in",
        ZoomOut = 19 => "zoom-out",
        ColResize = 20 => "col-resize",
        RowResize = 21 => "row-resize",
        EwResize = 22 => "ew-resize",
        NsResize = 23 => "ns-resize",
    }
}

code_enum! {
    /// The platform materials of `backdrop-filter: -nuc-material()`.
    pub enum Material: u8 {
        UltraThin = 0 => "ultra-thin",
        Thin = 1 => "thin",
        Regular = 2 => "regular",
        Thick = 3 => "thick",
        Chrome = 4 => "chrome",
        Glass = 5 => "glass",
        GlassClear = 6 => "glass-clear",
        /// The material of the platform's bars.
        Bar = 7 => "bar",
    }
}

code_enum! {
    /// `direction` (CSS Writing Modes 3): the inline base direction. Inherited.
    pub enum Direction: u16 {
        Ltr = 0 => "ltr",
        Rtl = 1 => "rtl",
    }
}

code_enum! {
    /// A color space: of `color-mix()`, of a gradient's interpolation, of `color()`.
    pub enum ColorSpace: u8 {
        Srgb = 0 => "srgb",
        SrgbLinear = 1 => "srgb-linear",
        Oklab = 2 => "oklab",
        Oklch = 3 => "oklch",
        Lab = 4 => "lab",
        Lch = 5 => "lch",
        Hsl = 6 => "hsl",
        Hwb = 7 => "hwb",
        XyzD65 = 8 => "xyz-d65",
        XyzD50 = 9 => "xyz-d50",
        DisplayP3 = 10 => "display-p3",
        A98Rgb = 11 => "a98-rgb",
        ProphotoRgb = 12 => "prophoto-rgb",
        Rec2020 = 13 => "rec2020",
    }
}

code_enum! {
    /// The hue interpolation method of a polar space (CSS Color 4 §12.4).
    pub enum HueMethod: u8 {
        Shorter = 0 => "shorter",
        Longer = 1 => "longer",
        Increasing = 2 => "increasing",
        Decreasing = 3 => "decreasing",
    }
}

/// `font-variant-numeric`: the bits of its keyword value; 0 is `normal`.
pub struct FontVariantNumeric;

impl FontVariantNumeric {
    pub const LINING_NUMS: u16 = 1;
    pub const OLDSTYLE_NUMS: u16 = 2;
    pub const PROPORTIONAL_NUMS: u16 = 4;
    pub const TABULAR_NUMS: u16 = 8;
    pub const DIAGONAL_FRACTIONS: u16 = 16;
    pub const STACKED_FRACTIONS: u16 = 32;
    pub const ORDINAL: u16 = 64;
    pub const SLASHED_ZERO: u16 = 128;
    /// `(bit, name)` of every value.
    pub const ALL: [(u16, &'static str); 8] = [
        (Self::LINING_NUMS, "lining-nums"),
        (Self::OLDSTYLE_NUMS, "oldstyle-nums"),
        (Self::PROPORTIONAL_NUMS, "proportional-nums"),
        (Self::TABULAR_NUMS, "tabular-nums"),
        (Self::DIAGONAL_FRACTIONS, "diagonal-fractions"),
        (Self::STACKED_FRACTIONS, "stacked-fractions"),
        (Self::ORDINAL, "ordinal"),
        (Self::SLASHED_ZERO, "slashed-zero"),
    ];

    /// The CSS value of a set; 0 is `normal`.
    pub fn text(bits: u16) -> String {
        bits_text(bits, &Self::ALL, "normal")
    }
}

/// `font-variant-ligatures`: the bits of its keyword value; 0 is `normal`.
pub struct FontVariantLigatures;

impl FontVariantLigatures {
    pub const COMMON: u16 = 1;
    pub const NO_COMMON: u16 = 2;
    pub const DISCRETIONARY: u16 = 4;
    pub const NO_DISCRETIONARY: u16 = 8;
    pub const HISTORICAL: u16 = 16;
    pub const NO_HISTORICAL: u16 = 32;
    pub const CONTEXTUAL: u16 = 64;
    pub const NO_CONTEXTUAL: u16 = 128;
    /// `none`: every ligature and contextual alternate off.
    pub const NONE: u16 = 256;
    /// `(bit, name)` of every value.
    pub const ALL: [(u16, &'static str); 9] = [
        (Self::COMMON, "common-ligatures"),
        (Self::NO_COMMON, "no-common-ligatures"),
        (Self::DISCRETIONARY, "discretionary-ligatures"),
        (Self::NO_DISCRETIONARY, "no-discretionary-ligatures"),
        (Self::HISTORICAL, "historical-ligatures"),
        (Self::NO_HISTORICAL, "no-historical-ligatures"),
        (Self::CONTEXTUAL, "contextual"),
        (Self::NO_CONTEXTUAL, "no-contextual"),
        (Self::NONE, "none"),
    ];

    /// The CSS value of a set; 0 is `normal`.
    pub fn text(bits: u16) -> String {
        bits_text(bits, &Self::ALL, "normal")
    }
}

/// A set of bits as names joined by `+`; an unknown bit prints as `#<bit>`.
fn bits_text(bits: u16, all: &[(u16, &str)], zero: &str) -> String {
    if bits == 0 {
        return zero.to_owned();
    }
    (0..16)
        .map(|b| 1u16 << b)
        .filter(|bit| bits & bit != 0)
        .map(|bit| match all.iter().find(|(k, _)| *k == bit) {
            Some((_, name)) => (*name).to_owned(),
            None => format!("#{bit}"),
        })
        .collect::<Vec<_>>()
        .join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bit_sets_print_as_css() {
        assert_eq!(FontVariantNumeric::text(0), "normal");
        assert_eq!(
            FontVariantNumeric::text(
                FontVariantNumeric::TABULAR_NUMS | FontVariantNumeric::SLASHED_ZERO
            ),
            "tabular-nums+slashed-zero"
        );
        assert_eq!(FontVariantLigatures::text(1 << 12), "#4096");
    }

    #[test]
    fn codes_round_trip() {
        for b in BlendMode::ALL {
            assert_eq!(BlendMode::from_code(b.code()), *b);
            assert_eq!(BlendMode::from_name(b.name().unwrap()), Some(*b));
        }
        assert_eq!(LineStyle::from_code(42), LineStyle::Unknown(42));
        assert_eq!(Material::Glass.code(), 5);
    }
}
