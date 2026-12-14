//! A node's computed visual styles: from the values its parent passes down and its own
//! declarations, the values the host paints with, and what its children inherit.
//!
//! - One appearance: the declarations come resolved for the current appearance (`css-vars`
//!   picks `light-dark()`, `css-match` the `@media` queries), so a theme switch means computing
//!   again.
//! - A node is a [`NodeKind`], whose style list is the catalog's (`css_schema::catalog::styles`);
//!   there is no platform stylesheet.
//! - The root inherits nothing: a text whose ancestors declare no color gets none and draws in
//!   its native default. Only `currentcolor` with no declared color reads the root's color,
//!   `var(--label)` ([`ROOT_COLOR`]).
//! - Lengths resolve through `css-values` ([`len`]): `em` is the node's font size as layout
//!   has it ([`PaintEnv::lens`]), not computed again here; viewport and container units are
//!   resolved directly.
//! - `inherit` on a property that doesn't inherit (which `css-vars` leaves as
//!   `Wide(p, Inherit)`) takes the parent's last declaration of it, its `em` lengths made
//!   absolute, kept in [`Inherited`]'s `own`.
//! - No `vertical-align` of a span (no spans), no custom properties (`css-vars` substitutes
//!   them before).

use std::sync::Arc;

use css_schema::catalog::styles;
use css_schema::{self as schema, Style as Decl, StyleProp};

use css_values::{Lens, MEDIUM, no_border};

use crate::value::StyleValue;

/// What lengths resolve against (`rf`, `em`): `css-values`' [`Lens`].
pub(crate) type Units = Lens;

/// A length in pt (through `css_values::len`).
pub(crate) fn len(l: schema::Length, units: Units) -> f32 {
    css_values::len(l, &units)
}

/// The color `currentcolor` is when no ancestor declares a `color`: the platform's label
/// color, also the value of `color: initial`.
pub const ROOT_COLOR: StyleValue = StyleValue::ColorRole(schema::ColorRole::Label);

/// What a node's visual styles are computed in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaintEnv {
    /// The node's own lens, as layout resolves its lengths with (`css-values`): `rf` the root
    /// font size (`rem`), `em` the node's computed font size, the viewport and the query
    /// container (`vw`, `cqw`, …).
    pub lens: Lens,
}

/// What a node's view is, for the styles it takes (the catalog's style lists).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NodeKind {
    /// A box (`View`, `core.box`, `styles::BOX`): no text styles.
    Box,
    /// A box that scrolls: `core.scroll` (`styles::SCROLL`).
    Scroll,
    /// A text (`Label`): `core.text` (`styles::TEXT`): the text styles and a box's.
    Text,
    /// A text field drawn by the platform: `core.text-field` (`styles::TEXT_FIELD`); with
    /// `appearance: none`, or once the author gives it a box style of the custom list (a
    /// border, a radius, a shadow, a background image…), one the author draws
    /// (`styles::TEXT_FIELD_CUSTOM`): a text field is a devolvable widget (CSS UI 4 §7.2.1),
    /// as in a browser, and React Native's `TextInput` takes them too.
    TextField,
    /// An image: `core.image` (`styles::IMAGE`).
    Image,
    /// A styled run inside a text (a nested text): an inline box as far as a native label can draw one. The text
    /// styles of a run ([`RUN`]), nothing of a box.
    Run,
}

/// The styles a run inside a text takes: what a label draws per range of its string. The paragraph's own
/// (`text-align`, `line-height`, `line-clamp`, wrapping, the indent) and a box's are left out.
pub const RUN: &[StyleProp] = &[
    StyleProp::Color,
    StyleProp::BackgroundColor,
    StyleProp::Opacity,
    StyleProp::FontSize,
    StyleProp::FontWeight,
    StyleProp::LetterSpacing,
    StyleProp::FontStyle,
    StyleProp::FontFamily,
    StyleProp::TextDecorationLine,
    StyleProp::TextDecorationColor,
    StyleProp::TextDecorationStyle,
    StyleProp::TextTransform,
    StyleProp::FontVariantNumeric,
    StyleProp::FontVariantCaps,
    StyleProp::FontVariantLigatures,
    StyleProp::FontVariantPosition,
    StyleProp::FontFeatureSettings,
    StyleProp::FontVariationSettings,
    StyleProp::FontWidth,
    StyleProp::FontOpticalSizing,
    StyleProp::FontKerning,
];

const fn prop_mask(props: &[StyleProp]) -> [u64; 4] {
    let mut mask = [0u64; 4];
    let mut i = 0;
    while i < props.len() {
        let code = props[i].code() as usize;
        mask[code >> 6] |= 1u64 << (code & 63);
        i += 1;
    }
    mask
}

#[inline]
const fn mask_has(mask: &[u64; 4], p: StyleProp) -> bool {
    let code = p.code() as usize;
    code < 256 && (mask[code >> 6] & (1u64 << (code & 63))) != 0
}

const MASK_BOX: [u64; 4] = prop_mask(styles::BOX);
const MASK_SCROLL: [u64; 4] = prop_mask(styles::SCROLL);
const MASK_TEXT: [u64; 4] = prop_mask(styles::TEXT);
const MASK_IMAGE: [u64; 4] = prop_mask(styles::IMAGE);
const MASK_RUN: [u64; 4] = prop_mask(RUN);
const MASK_TEXT_FIELD: [u64; 4] = prop_mask(styles::TEXT_FIELD);
const MASK_TEXT_FIELD_CUSTOM: [u64; 4] = prop_mask(styles::TEXT_FIELD_CUSTOM);

impl NodeKind {
    fn accepted_mask<'a>(self, get: impl Fn(StyleProp) -> Option<&'a StyleValue>) -> [u64; 4] {
        match self {
            NodeKind::Box => MASK_BOX,
            NodeKind::Scroll => MASK_SCROLL,
            NodeKind::Text => MASK_TEXT,
            NodeKind::Image => MASK_IMAGE,
            NodeKind::Run => MASK_RUN,
            NodeKind::TextField => {
                let none = StyleValue::Keyword(schema::Appearance::None.code());
                if get(StyleProp::Appearance) == Some(&none)
                    || styles::TEXT_FIELD_CUSTOM.iter().any(|p| {
                        !mask_has(&MASK_TEXT_FIELD, *p)
                            && get(*p).is_some_and(|v| *v != StyleValue::Null)
                    })
                {
                    MASK_TEXT_FIELD_CUSTOM
                } else {
                    MASK_TEXT_FIELD
                }
            }
        }
    }

    fn accepted_by<'a>(
        self,
        get: impl Fn(StyleProp) -> Option<&'a StyleValue>,
    ) -> &'static [StyleProp] {
        match self {
            NodeKind::Box => styles::BOX,
            NodeKind::Scroll => styles::SCROLL,
            NodeKind::Text => styles::TEXT,
            NodeKind::Image => styles::IMAGE,
            NodeKind::Run => RUN,
            NodeKind::TextField => {
                let none = StyleValue::Keyword(schema::Appearance::None.code());
                if get(StyleProp::Appearance) == Some(&none)
                    || styles::TEXT_FIELD_CUSTOM.iter().any(|p| {
                        styles::TEXT_FIELD
                            .binary_search_by_key(&p.code(), |q| q.code())
                            .is_err()
                            && get(*p).is_some_and(|v| *v != StyleValue::Null)
                    })
                {
                    styles::TEXT_FIELD_CUSTOM
                } else {
                    styles::TEXT_FIELD
                }
            }
        }
    }

    /// The styles a node of this kind takes, given its computed `styles` (a control the author
    /// draws, `appearance: none`, takes its custom list).
    pub fn accepted(self, styles: &[(StyleProp, StyleValue)]) -> &'static [StyleProp] {
        self.accepted_by(|p| styles.iter().find(|(q, _)| *q == p).map(|(_, v)| v))
    }
}

/// The computed values a node hands its children: the inherited visual properties, its
/// font size for their `font-size` in `em`, and its own declarations of the properties that
/// don't inherit, for a child's `inherit`. Cheap to clone: the lists are shared.
///
/// Two nodes' values are equal when their children compute the same: an engine may skip the
/// children's visual styles when a node's `Inherited` didn't change. A change of a
/// non-inherited declaration (`own`) changes it too, since a child may `inherit` it.
#[derive(Clone, Debug, PartialEq)]
pub struct Inherited {
    pub(crate) color: StyleValue,
    pub(crate) font_size: StyleValue,
    pub(crate) font_weight: StyleValue,
    pub(crate) text_align: StyleValue,
    /// `accent-color`; `Null` is `auto`.
    pub(crate) accent_color: StyleValue,
    /// The inherited text styles ([`TEXT_PROPS`]); `None` while every one has its
    /// initial value. Shared by pointer down a subtree that doesn't change them.
    pub(crate) text: Option<Arc<TextInherited>>,
    /// The computed `color-scheme`: the schemes the subtree allows.
    pub(crate) scheme: schema::SchemeAllow,
    /// The computed `direction`: `ltr` or `rtl`. Inherited.
    pub(crate) direction: schema::Direction,
    /// Whether `direction` was explicitly declared on this node or an ancestor (so `direction: ltr`
    /// is emitted on the paint wire too, while default LTR apps emit zero `Direction` records).
    pub(crate) direction_explicit: bool,
    /// `interpolate-size: allow-keywords` (CSS Values 5): a size keyword interpolates with a
    /// length in the node's transitions and animations. Not visual: carried here because it
    /// inherits, as the visual properties do.
    pub(crate) interpolate_keywords: bool,
    /// `text-shadow`; `None` is `none`.
    pub(crate) text_shadow: Option<Arc<Vec<InhShadow>>>,
    /// The codes of `visibility` (its used value, never `collapse`), `pointer-events`,
    /// `cursor` and the used `user-select` (`none` at the root); 0 is each one's
    /// initial value.
    pub(crate) behaviour: [u16; 4],
    /// The paint wire omits both the root default and `user-select: none`
    /// (code zero). A host with native selection needs to distinguish them.
    selection_disabled: bool,
    /// The node's computed font size in pt: what `em` in a child's `font-size` is of.
    pub(crate) em: f32,
    /// The node's last declaration of each visual property that doesn't inherit, `em` made
    /// absolute; `None` when it has none.
    pub(crate) own: Option<Arc<[Decl]>>,
}

impl Inherited {
    /// The node's computed `color`, for resolving `currentcolor`.
    pub fn color(&self) -> &StyleValue {
        &self.color
    }

    /// The node's computed `accent-color` (`StyleValue::Null` is `auto`).
    pub fn accent_color(&self) -> &StyleValue {
        &self.accent_color
    }

    /// The computed value of a text style that sizes a text and inherits, for motion (the
    /// engine steps these itself): `font-size` as a number in pt, `line-height` and
    /// `letter-spacing` as the painter gets them (`Null`: `normal`).
    pub fn text_metric(&self, prop: StyleProp) -> StyleValue {
        match prop {
            StyleProp::FontSize => StyleValue::Number(self.em),
            _ => self
                .text
                .as_ref()
                .and_then(|t| {
                    let code = prop.code();
                    t.0.binary_search_by_key(&code, |(p, _)| p.code())
                        .ok()
                        .map(|i| t.0[i].1.clone())
                })
                .unwrap_or(StyleValue::Null),
        }
    }
}

/// The inherited text styles beyond the first five, in ascending [`StyleProp::code`] order (the
/// order of [`TextInherited`]'s values).
pub(crate) const TEXT_PROPS: [StyleProp; 29] = [
    StyleProp::LineHeight,
    StyleProp::LetterSpacing,
    StyleProp::FontStyle,
    StyleProp::FontFamily,
    StyleProp::TextDecorationLine,
    StyleProp::TextDecorationColor,
    StyleProp::TextDecorationStyle,
    StyleProp::OverflowWrap,
    StyleProp::WordBreak,
    StyleProp::Hyphens,
    StyleProp::TextTransform,
    StyleProp::TextWrapMode,
    StyleProp::WhiteSpaceCollapse,
    StyleProp::TextWrapStyle,
    StyleProp::TextIndent,
    StyleProp::TextUnderlineOffset,
    StyleProp::TextDecorationThickness,
    StyleProp::TextUnderlinePosition,
    // Fonts.
    StyleProp::FontVariantNumeric,
    StyleProp::FontVariantCaps,
    StyleProp::FontVariantLigatures,
    StyleProp::FontVariantPosition,
    StyleProp::FontFeatureSettings,
    StyleProp::FontVariationSettings,
    StyleProp::FontWidth,
    StyleProp::FontOpticalSizing,
    StyleProp::FontKerning,
    StyleProp::TabSize,
    StyleProp::WordSpacing,
];

/// The computed values of [`TEXT_PROPS`] that aren't their initial value (`Null`), in the order
/// of their codes: most texts set few of them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TextInherited(pub Vec<(StyleProp, StyleValue)>);

impl Inherited {
    /// What the root node inherits: nothing declared — every inherited property at the
    /// platform's own value (`Null`), the scheme following the system (as
    /// `:root { color-scheme: light dark }` would), `user-select: none`.
    /// Whether the node's computed `visibility` hides it (`hidden`; `collapse` is sent as it).
    pub fn hidden(&self) -> bool {
        self.behaviour[0] != schema::Visibility::Visible.code()
    }

    /// Whether the node's computed `text-wrap-mode` is `nowrap` (`white-space: nowrap`): its text is one line.
    #[inline]
    pub fn nowrap(&self) -> bool {
        self.text.as_ref().is_some_and(|t| {
            let code = StyleProp::TextWrapMode.code();
            t.0.binary_search_by_key(&code, |(p, _)| p.code())
                .is_ok_and(|i| t.0[i].1 != StyleValue::Null)
        })
    }

    /// `true` when `parent.text` has no `TextDecorationLine` or already carries a non-null
    /// `TextDecorationColor`, so a layout-only box does not synthesize `TextDecorationColor`.
    #[inline]
    fn decoration_color_settled(&self) -> bool {
        let Some(t) = &self.text else {
            return true;
        };
        let has_line = t
            .0
            .binary_search_by_key(&StyleProp::TextDecorationLine.code(), |(p, _)| p.code())
            .is_ok_and(|i| t.0[i].1 != StyleValue::Null);
        if !has_line {
            return true;
        }
        t.0.binary_search_by_key(&StyleProp::TextDecorationColor.code(), |(p, _)| p.code())
            .is_ok_and(|i| t.0[i].1 != StyleValue::Null)
    }

    /// `true` when a `NodeKind::Box` with no paint-affecting declarations emits an empty paint list
    /// and does not alter `Inherited::text`.
    #[inline]
    pub fn has_no_box_output(&self) -> bool {
        self.behaviour[0] == 0
            && self.behaviour[1] == 0
            && self.behaviour[2] == 0
            && self.decoration_color_settled()
    }

    /// `true` when a `NodeKind::Box` with no paint-affecting declarations produces an empty paint
    /// list and an `Inherited` equal to `self` (so the caller can reuse `Rc::clone(&parent.paint)`).
    #[inline]
    pub fn is_box_transparent(&self, em: f32) -> bool {
        self.has_no_box_output() && self.own.is_none() && self.em == em
    }

    /// Whether the node's computed `pointer-events` is `none`.
    pub fn no_pointer(&self) -> bool {
        self.behaviour[1] == schema::PointerEvents::None.code()
    }

    /// Only `none` and `all` constrain descendants whose `user-select` is auto.
    /// With no authored constraint a host can preserve its native default.
    pub fn selection_constraint(&self) -> Option<schema::UserSelect> {
        if self.selection_disabled {
            Some(schema::UserSelect::None)
        } else if self.behaviour[3] == schema::UserSelect::All.code() {
            Some(schema::UserSelect::All)
        } else {
            None
        }
    }

    /// `rem` is the root font size in pt: what `em` in the root's `font-size` is of (CSS's
    /// initial `medium`).
    pub fn root(rem: f32) -> Inherited {
        Inherited {
            color: StyleValue::Null,
            font_size: StyleValue::Null,
            font_weight: StyleValue::Null,
            text_align: StyleValue::Null,
            accent_color: StyleValue::Null,
            text: None,
            scheme: schema::SchemeAllow::LightDark,
            direction: schema::Direction::Ltr,
            direction_explicit: false,
            interpolate_keywords: false,
            text_shadow: None,
            behaviour: [0; 4],
            selection_disabled: false,
            em: rem,
            own: None,
        }
    }
}

/// Whether declaration `d` is read by `compute_visual` (visual/paint properties, borders,
/// overflow, `direction`, `color-scheme`, `interpolate-size`, or any unresolved `Pending`).
#[inline]
pub fn decl_affects_paint(d: &Decl) -> bool {
    if matches!(d, Decl::Pending { .. }) {
        return true;
    }
    let p = d.prop().to_physical(false);
    p.is_visual()
        || matches!(
            p,
            StyleProp::OverflowX
                | StyleProp::OverflowY
                | StyleProp::BorderTopWidth
                | StyleProp::BorderRightWidth
                | StyleProp::BorderBottomWidth
                | StyleProp::BorderLeftWidth
                | StyleProp::Direction
                | StyleProp::ColorScheme
                | StyleProp::InterpolateSize
        )
}

/// The initial value of an inherited property: the platform's label color for `color`, the body
/// text style for `font-size` and `font-weight`, `start` for `text-align`, else the platform's
/// own (`Null`).
fn initial_inherited(p: StyleProp) -> StyleValue {
    match p {
        StyleProp::Color => ROOT_COLOR,
        StyleProp::FontSize | StyleProp::FontWeight => {
            StyleValue::TextStyle(schema::TextStyle::Body)
        }
        StyleProp::TextAlign => StyleValue::Keyword(schema::TextAlign::Start.code()),
        _ => StyleValue::Null,
    }
}

/// The numeric weight of an inherited `font-weight`: a number as it is; a text style's weight as
/// UIKit gives it (`UIFont.preferredFont(forTextStyle:)`: `headline` is semibold, every other
/// style regular), until a platform hands the engine its own; the initial value (no ancestor
/// declares one) regular.
fn weight_of(v: &StyleValue) -> f32 {
    match v {
        StyleValue::Number(n) => *n,
        StyleValue::TextStyle(schema::TextStyle::Headline) => 600.0,
        _ => 400.0,
    }
}

/// `bolder` / `lighter` against the parent's weight (CSS Fonts 4 §2.2, the table of relative
/// weights).
pub(crate) fn relative_weight(parent: f32, w: schema::FontWeight) -> f32 {
    let bolder = w == schema::FontWeight::Bolder;
    match parent {
        p if p < 100.0 => {
            if bolder {
                400.0
            } else {
                p
            }
        }
        p if p < 350.0 => {
            if bolder {
                400.0
            } else {
                100.0
            }
        }
        p if p < 550.0 => {
            if bolder {
                700.0
            } else {
                100.0
            }
        }
        p if p < 750.0 => {
            if bolder {
                900.0
            } else {
                400.0
            }
        }
        p if p < 900.0 => {
            if bolder {
                900.0
            } else {
                700.0
            }
        }
        p => {
            if bolder {
                p
            } else {
                700.0
            }
        }
    }
}

/// What `currentcolor` is for a node whose computed `color` is `color`.
fn current_of(color: &StyleValue) -> StyleValue {
    match color {
        StyleValue::Null => ROOT_COLOR,
        c => c.clone(),
    }
}

/// Whether a declaration is one a child may `inherit` from [`Inherited::own`].
fn kept_for_children(d: &Decl) -> bool {
    let p = d.prop();
    p.is_visual() && !p.inherits() && !matches!(d, Decl::Wide(..))
}

/// `inherit` on a visual property that doesn't inherit: the parent's last declaration of it,
/// else nothing (the initial value). A `Wide(p, Inherit)` of a layout property is left out:
/// layout has it.
fn substitute_inherit<'a>(decls: &'a [Decl], parent: &Inherited) -> std::borrow::Cow<'a, [Decl]> {
    if !decls
        .iter()
        .any(|d| matches!(d, Decl::Wide(_, schema::CssWide::Inherit)))
    {
        return std::borrow::Cow::Borrowed(decls);
    }
    let from = parent.own.as_deref().unwrap_or(&[]);
    let mut out = Vec::with_capacity(decls.len());
    for d in decls {
        match d {
            Decl::Wide(p, schema::CssWide::Inherit) => {
                if let Some(x) = from.iter().rev().find(|x| x.prop() == *p) {
                    out.push(x.clone());
                }
            }
            d => out.push(d.clone()),
        }
    }
    std::borrow::Cow::Owned(out)
}

/// The node's last declaration of each visual property that doesn't inherit, its `em`
/// lengths in px of `em` (a computed value is absolute).
fn own_for_children(decls: &[Decl], em: f32) -> Option<Arc<[Decl]>> {
    let mut seen = [0u64; 4];
    let mut out: Vec<Decl> = Vec::new();
    for (idx, d) in decls.iter().rev().enumerate() {
        if !kept_for_children(d) {
            continue;
        }
        let p = d.prop();
        let code = usize::from(p.code());
        if code < 256 {
            let word = &mut seen[code >> 6];
            let mask = 1u64 << (code & 63);
            if *word & mask != 0 {
                continue;
            }
            *word |= mask;
        } else if out.iter().any(|x| x.prop() == p) {
            continue;
        }
        if out.is_empty() {
            out.reserve((decls.len() - idx).min(VALUE_SLOTS));
        }
        let mut d = d.clone();
        d.lengths_mut(&mut |l| {
            if l.unit == schema::LengthUnit::Em {
                *l = schema::Length::px(l.value * em);
            }
        });
        out.push(d);
    }
    if out.is_empty() {
        return None;
    }
    out.reverse();
    Some(Arc::from(out))
}

fn color(c: &schema::Color) -> StyleValue {
    if crate::colors::waits_for_color(c) {
        // `compute_visual` resolves it once it knows the node's computed `color`.
        return StyleValue::Null;
    }
    crate::colors::resolve(c, &StyleValue::Null)
}

/// A declaration's color that waits for the node's computed `color`: `currentcolor`, or an
/// expression.
fn waiting_color(d: &Decl) -> Option<&schema::Color> {
    match d {
        Decl::Color(c)
        | Decl::BackgroundColor(c)
        | Decl::BorderTopColor(c)
        | Decl::BorderRightColor(c)
        | Decl::BorderBottomColor(c)
        | Decl::BorderLeftColor(c)
        | Decl::AccentColor(c)
        | Decl::TextDecorationColor(c)
        | Decl::OutlineColor(Some(c)) => crate::colors::waits_for_color(c).then_some(c),
        _ => None,
    }
}

/// A computed color as the color of a shadow.
fn shadow_color(v: &StyleValue) -> crate::value::ShadowColor {
    use crate::value::{HostColor, ShadowColor};
    match v {
        StyleValue::ColorSet(set) => ShadowColor::Set(set.clone()),
        v => ShadowColor::Color(
            v.as_color()
                .unwrap_or(HostColor::Role(schema::ColorRole::Label)),
        ),
    }
}

/// The declarations of a node's background and transforms.
#[derive(Default)]
struct Extras<'a> {
    bg: crate::paint::Background<'a>,
    tf: crate::paint::Transforms<'a>,
    /// The mask's layers, as a background's.
    mask: crate::paint::Background<'a>,
}

/// The last `box-shadow` of a node: of plain lengths, or with expressions.
#[derive(Clone, Copy)]
enum ShadowSrc<'a> {
    Plain(&'a [schema::BoxShadow]),
    Calc(&'a [schema::ShadowDecl]),
}

/// A computed `box-shadow`: lengths in pt, a shadow without a color in
/// `own`, the node's computed `color`. `none` is `Null`.
fn shadows(list: ShadowSrc<'_>, rf: Units, own: &StyleValue) -> Option<StyleValue> {
    let fin = |v: f32| if v.is_finite() { v } else { 0.0 };
    let color = |c: &schema::Color| shadow_color(&crate::colors::resolve(c, own));
    let computed: Vec<crate::value::Shadow> = match list {
        ShadowSrc::Plain(list) => list
            .iter()
            .map(|s| crate::value::Shadow {
                x: fin(len(s.x, rf)),
                y: fin(len(s.y, rf)),
                blur: fin(len(s.blur, rf)).max(0.0),
                spread: fin(len(s.spread, rf)),
                inset: s.inset,
                color: color(&s.color),
            })
            .collect(),
        ShadowSrc::Calc(list) => list
            .iter()
            .map(|s| crate::value::Shadow {
                x: fin(calc_at(&s.x, rf, 0.0)),
                y: fin(calc_at(&s.y, rf, 0.0)),
                blur: fin(calc_at(&s.blur, rf, 0.0)).max(0.0),
                spread: fin(calc_at(&s.spread, rf, 0.0)),
                inset: s.inset,
                color: color(&s.color),
            })
            .collect(),
    };
    if computed.is_empty() {
        return Some(StyleValue::Null);
    }
    StyleValue::shadows(&computed)
}

/// A computed `filter` or `backdrop-filter`: lengths in pt, the amounts CSS
/// clamps at 1 clamped, the colors resolved against the node's `color`; `none` is `null`.
fn filters(list: &[schema::filter::FilterFn], rf: Units, own: &StyleValue) -> StyleValue {
    use crate::value::Filter as F;
    use schema::filter::FilterFn as D;
    if list.is_empty() {
        return StyleValue::Null;
    }
    let fin = |v: f32| if v.is_finite() { v } else { 0.0 };
    let color = |c: &schema::Color| crate::paint::color_value(crate::colors::resolve(c, own));
    let out: Vec<F> = list
        .iter()
        .map(|f| match f {
            D::Blur(l) => F::Blur(fin(len(*l, rf)).max(0.0)),
            D::Brightness(v) => F::Brightness(fin(*v)),
            D::Contrast(v) => F::Contrast(fin(*v)),
            D::Saturate(v) => F::Saturate(fin(*v)),
            D::HueRotate(a) => F::HueRotate(fin(*a)),
            D::Grayscale(v) => F::Grayscale(fin(*v).min(1.0)),
            D::Invert(v) => F::Invert(fin(*v).min(1.0)),
            D::Opacity(v) => F::Opacity(fin(*v).min(1.0)),
            D::Sepia(v) => F::Sepia(fin(*v).min(1.0)),
            D::DropShadow {
                x,
                y,
                blur,
                color: c,
            } => F::DropShadow {
                x: fin(len(*x, rf)),
                y: fin(len(*y, rf)),
                blur: fin(len(*blur, rf)).max(0.0),
                color: color(c.as_ref().unwrap_or(&schema::Color::Current)),
            },
            D::Material(m, tint) => F::Material {
                material: *m,
                tint: tint.as_ref().map(color),
            },
        })
        .collect();
    StyleValue::Filters(out.into())
}

/// One `Filters` value from its value in each appearance: where only colors differ, each a
/// color resolved — or, when it reads `currentcolor`, as declared, for each element's own.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct InhShadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub color: InhColor,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum InhColor {
    Value(StyleValue),
    Current(schema::Color),
}

/// The computed value of a visual declaration; `None` for a layout one.
fn visual_value(d: &Decl, rf: Units) -> Option<(StyleProp, StyleValue)> {
    let v = match d {
        Decl::Color(c)
        | Decl::BackgroundColor(c)
        | Decl::BorderTopColor(c)
        | Decl::BorderRightColor(c)
        | Decl::BorderBottomColor(c)
        | Decl::BorderLeftColor(c) => color(c),
        Decl::Opacity(o) => StyleValue::Number(if o.is_nan() { 1.0 } else { o.clamp(0.0, 1.0) }),
        // A layout property whose used value the host needs too: a view
        // clips what overflows it. `visible` is the view's own.
        Decl::Overflow(schema::Overflow::Visible) | Decl::OverflowY(schema::Overflow::Visible) => {
            StyleValue::Null
        }
        Decl::Overflow(k) | Decl::OverflowY(k) => StyleValue::Keyword(u16::from(k.code())),
        Decl::BorderTopWidth(l)
        | Decl::BorderRightWidth(l)
        | Decl::BorderBottomWidth(l)
        | Decl::BorderLeftWidth(l) => StyleValue::Number(len(*l, rf).max(0.0)),
        Decl::FontSize(schema::FontSize::Length(l)) => StyleValue::Number(len(*l, rf).max(0.0)),
        Decl::FontSize(schema::FontSize::Role(t))
        | Decl::FontWeight(schema::FontWeight::Role(t)) => StyleValue::TextStyle(*t),
        Decl::FontWeight(schema::FontWeight::Number(w)) => StyleValue::Number(if w.is_nan() {
            400.0
        } else {
            w.clamp(1.0, 1000.0)
        }),
        Decl::TextAlign(a) => StyleValue::Keyword(a.code()),
        Decl::LineClamp(n) => StyleValue::Int(i32::try_from(*n).unwrap_or(i32::MAX)),
        Decl::AccentColor(c) => color(c),
        Decl::Appearance(a) => StyleValue::Keyword(a.code()),
        // The text styles: an initial value is the platform's own, so it is `Null` — it takes
        // an inherited value back and nothing is sent for it.
        Decl::LineHeight(h) => match h {
            schema::LineHeight::Normal => StyleValue::Null,
            schema::LineHeight::Number(k) => StyleValue::Em(k.max(0.0)),
            schema::LineHeight::Percent(p) => StyleValue::Em((p / 100.0).max(0.0)),
            schema::LineHeight::Length(l) => relative(*l, rf, false),
        },
        Decl::LetterSpacing(None) => StyleValue::Null,
        Decl::LetterSpacing(Some(l)) => relative(*l, rf, true),
        Decl::FontFamily(names) => {
            let families: Vec<crate::value::Family> = names
                .iter()
                .map(|n| match n {
                    schema::FontFamilyName::Generic(g) => crate::value::Family::Generic(*g),
                    schema::FontFamilyName::Named(name) => {
                        crate::value::Family::Named(name.as_str().into())
                    }
                })
                .collect();
            StyleValue::families(&families)?
        }
        Decl::FontStyle(schema::FontStyle::Normal) => StyleValue::Null,
        Decl::FontStyle(k) => StyleValue::Keyword(k.code()),
        Decl::TextDecorationLine(0) => StyleValue::Null,
        Decl::TextDecorationLine(bits) => StyleValue::Keyword(*bits),
        Decl::TextDecorationColor(c) => color(c),
        Decl::TextDecorationStyle(schema::TextDecorationStyle::Solid) => StyleValue::Null,
        Decl::TextDecorationStyle(k) => StyleValue::Keyword(k.code()),
        Decl::OverflowWrap(schema::OverflowWrap::Normal) => StyleValue::Null,
        Decl::OverflowWrap(k) => StyleValue::Keyword(k.code()),
        Decl::WordBreak(schema::WordBreak::Normal) => StyleValue::Null,
        Decl::WordBreak(k) => StyleValue::Keyword(k.code()),
        Decl::Hyphens(schema::Hyphens::Manual) => StyleValue::Null,
        Decl::Hyphens(k) => StyleValue::Keyword(k.code()),
        Decl::TextTransform(schema::TextTransform::None) => StyleValue::Null,
        Decl::TextTransform(k) => StyleValue::Keyword(k.code()),
        // `round` is the platform's own: nothing to send.
        // Text: the initial values are the host's own.
        Decl::WhiteSpaceCollapse(schema::WhiteSpaceCollapse::Collapse)
        | Decl::TextWrapMode(schema::TextWrapMode::Wrap)
        | Decl::TextWrapStyle(schema::TextWrapStyle::Auto)
        | Decl::TextOverflow(schema::TextOverflow::Clip)
        | Decl::TextUnderlineOffset(None)
        | Decl::TextDecorationThickness(schema::Thickness::Auto)
        | Decl::TextUnderlinePosition(schema::TextUnderlinePosition::Auto)
        | Decl::WordSpacing(None) => StyleValue::Null,
        Decl::WhiteSpaceCollapse(k) => StyleValue::Keyword(k.code()),
        Decl::TextWrapMode(k) => StyleValue::Keyword(k.code()),
        Decl::TextWrapStyle(k) => StyleValue::Keyword(k.code()),
        Decl::TextOverflow(k) => StyleValue::Keyword(k.code()),
        Decl::TextUnderlinePosition(k) => StyleValue::Keyword(k.code()),
        Decl::TextUnderlineOffset(Some(v))
        | Decl::TextDecorationThickness(schema::Thickness::Length(v)) => match v {
            schema::LengthPercentage::Length(l) => {
                relative(*l, rf, matches!(d, Decl::TextUnderlineOffset(_)))
            }
            // A percentage is of `1em`.
            schema::LengthPercentage::Percent(p) => StyleValue::Em(p / 100.0),
        },
        Decl::TextDecorationThickness(schema::Thickness::FromFont) => StyleValue::Keyword(0),
        Decl::TextIndent(v, hanging, each) => {
            let (n, unit) = match v {
                schema::LengthPercentage::Length(l) => (len(*l, rf), 0.0),
                schema::LengthPercentage::Percent(p) => (*p, 1.0),
            };
            let flag = |b: bool| if b { 1.0 } else { 0.0 };
            // The internal form keeps a percentage to the end (`compute_visual`).
            StyleValue::Numbers(std::sync::Arc::from([n, flag(*hanging), flag(*each), unit]))
        }
        Decl::TabSize(schema::TabSize::Spaces(n)) if *n == 8.0 => StyleValue::Null,
        Decl::TabSize(schema::TabSize::Spaces(n)) => StyleValue::Int(n.round() as i32),
        Decl::TabSize(schema::TabSize::Length(l)) => StyleValue::Number(len(*l, rf).max(0.0)),
        Decl::WordSpacing(Some(l)) => relative(*l, rf, true),
        // Fonts: the initial values are the host's own.
        Decl::FontVariantNumeric(0)
        | Decl::FontVariantLigatures(0)
        | Decl::FontVariantCaps(schema::FontVariantCaps::Normal)
        | Decl::FontVariantPosition(schema::FontVariantPosition::Normal)
        | Decl::FontOpticalSizing(schema::FontOpticalSizing::Auto)
        | Decl::FontKerning(schema::FontKerning::Auto) => StyleValue::Null,
        Decl::FontWidth(p) if *p == 100.0 => StyleValue::Null,
        Decl::FontVariantNumeric(bits) | Decl::FontVariantLigatures(bits) => {
            StyleValue::Keyword(*bits)
        }
        Decl::FontVariantCaps(k) => StyleValue::Keyword(k.code()),
        Decl::FontVariantPosition(k) => StyleValue::Keyword(k.code()),
        Decl::FontOpticalSizing(k) => StyleValue::Keyword(k.code()),
        Decl::FontKerning(k) => StyleValue::Keyword(k.code()),
        Decl::FontWidth(p) => StyleValue::Number(*p),
        Decl::FontFeatureSettings(tags) | Decl::FontVariationSettings(tags) => {
            if tags.is_empty() {
                StyleValue::Null
            } else {
                StyleValue::TagValues(std::sync::Arc::from(tags.as_slice()))
            }
        }
        // A span's: pt up from the baseline; a percentage is of its `line-height`, after
        // the cascade (`compute_visual`).
        Decl::VerticalAlign(schema::VAlign::Keyword(schema::VerticalAlign::Baseline)) => {
            StyleValue::Null
        }
        Decl::VerticalAlign(schema::VAlign::Keyword(k)) => StyleValue::Keyword(k.code()),
        Decl::VerticalAlign(schema::VAlign::Shift(schema::LengthPercentage::Length(l))) => {
            StyleValue::Number(len(*l, rf))
        }
        Decl::VerticalAlign(schema::VAlign::Shift(schema::LengthPercentage::Percent(p))) => {
            StyleValue::Numbers(std::sync::Arc::from([*p]))
        }
        // `normal` is the host's own.
        Decl::MixBlendMode(schema::BlendMode::Normal) => StyleValue::Null,
        Decl::MixBlendMode(b) => StyleValue::Keyword(b.code()),
        // Every keyword, `fill` too: CSS's initial `fill` is not NitroUI's default (`cover`), so
        // only an undeclared `object-fit` leaves the image as NitroUI draws it.
        Decl::ObjectFit(k) => StyleValue::Keyword(k.code()),
        // `Lengths` from the start edges; `50% 50%` is the host's own.
        Decl::ObjectPosition(at) => {
            use crate::value::LengthValue as L;
            let axis = |a: schema::PositionAxis| match a.offset {
                schema::LengthPercentage::Percent(p) if a.from_end => L::Percent(100.0 - p),
                schema::LengthPercentage::Percent(p) => L::Percent(p),
                schema::LengthPercentage::Length(l) => L::Pt(len(l, rf)),
            };
            let (x, y) = (axis(at.x), axis(at.y));
            if (x, y) == (L::Percent(50.0), L::Percent(50.0)) {
                StyleValue::Null
            } else {
                StyleValue::Lengths(std::sync::Arc::from([x, y]))
            }
        }
        Decl::OverscrollBehaviorX(schema::OverscrollBehavior::Auto)
        | Decl::OverscrollBehaviorY(schema::OverscrollBehavior::Auto) => StyleValue::Null,
        Decl::OverscrollBehaviorX(k) | Decl::OverscrollBehaviorY(k) => {
            StyleValue::Keyword(k.code())
        }
        Decl::CornerShape(schema::CornerShape::Round) => StyleValue::Null,
        Decl::CornerShape(k) => StyleValue::Keyword(k.code()),
        // Kept as declared: `compute_visual` drops a side's width with its style, and the
        // style of a `solid` side.
        Decl::BorderTopStyle(k)
        | Decl::BorderRightStyle(k)
        | Decl::BorderBottomStyle(k)
        | Decl::BorderLeftStyle(k)
        | Decl::OutlineStyle(k) => StyleValue::Keyword(k.code()),
        Decl::OutlineWidth(l) => StyleValue::Number(len(*l, rf).max(0.0)),
        Decl::OutlineOffset(l) => StyleValue::Number(len(*l, rf)),
        Decl::OutlineColor(Some(c)) => color(c),
        Decl::OutlineColor(None) => StyleValue::Null,
        // A text length by an expression: points, of the node's font size.
        Decl::Calc(p, c) if schema::Calc::TEXT_PROPS.contains(p) => {
            let v = calc_at(c, rf, rf.em);
            let v = if v.is_finite() { v } else { 0.0 };
            match p {
                StyleProp::LetterSpacing
                | StyleProp::WordSpacing
                | StyleProp::TextUnderlineOffset => StyleValue::Number(v),
                _ => StyleValue::Number(v.max(0.0)),
            }
        }
        Decl::TextIndentCalc(c, hanging, each) => {
            let flag = |b: bool| if b { 1.0 } else { 0.0 };
            let mut n = vec![0.0, flag(*hanging), flag(*each), 0.0];
            if c.has_percent() {
                // Of the content box's width, after layout: evaluated in Rust (`eval_encoded`)
                // into a 3-number wire value `[v, hanging, each]`, so the prefix form stays local.
                n[3] = 2.0;
                encode_calc(c, rf, &mut n);
            } else {
                let v = calc_at(c, rf, 0.0);
                n[0] = if v.is_finite() { v } else { 0.0 };
            }
            StyleValue::Numbers(std::sync::Arc::from(n))
        }
        _ => return None,
    };
    Some((d.prop(), v))
}

/// An expression with its lengths in points, as numbers in prefix order: `0 pt`, `1 percent`,
/// `2 n …` a sum, `3 k …` a scale, `4 n …` a `min()`, `5 n …` a `max()`.
fn encode_calc(c: &schema::Calc, units: Units, out: &mut Vec<f32>) {
    use schema::Calc as C;
    let list = |tag: f32, v: &[C], out: &mut Vec<f32>| {
        out.extend([tag, v.len() as f32]);
        for c in v {
            encode_calc(c, units, out);
        }
    };
    match c {
        C::Length(l) => out.extend([0.0, len(*l, units)]),
        C::Percent(p) => out.extend([1.0, *p]),
        C::Env { fallback, .. } => match fallback {
            Some(f) => encode_calc(f, units, out),
            None => out.extend([0.0, 0.0]),
        },
        C::Sum(v) => list(2.0, v, out),
        C::Scale(e, k) => {
            out.extend([3.0, *k]);
            encode_calc(e, units, out);
        }
        C::Min(v) => list(4.0, v, out),
        C::Max(v) => list(5.0, v, out),
    }
}

/// The value of an expression [`encode_calc`] made, its percentages of `basis`; `None` for
/// numbers that are no expression.
fn eval_encoded(n: &mut dyn Iterator<Item = f32>, basis: f32) -> Option<f32> {
    let tag = n.next()?;
    let arg = n.next()?;
    let all = |n: &mut dyn Iterator<Item = f32>| -> Option<Vec<f32>> {
        (0..arg as usize).map(|_| eval_encoded(n, basis)).collect()
    };
    Some(match tag as u8 {
        0 => arg,
        1 => basis * arg / 100.0,
        2 => all(n)?.into_iter().sum(),
        3 => eval_encoded(n, basis)? * arg,
        4 => all(n)?.into_iter().reduce(f32::min)?,
        5 => all(n)?.into_iter().reduce(f32::max)?,
        _ => return None,
    })
}

/// A length of a text style that may be relative to the font size: `em` stays a multiple of
/// the view's own font size, which only the host knows under a text style
/// (`Em`); `px` and `rem` are pt.
fn relative(l: schema::Length, rf: Units, negative: bool) -> StyleValue {
    let clamp = |v: f32| if negative { v } else { v.max(0.0) };
    match l.unit {
        schema::LengthUnit::Em => StyleValue::Em(clamp(l.value)),
        _ => StyleValue::Number(clamp(len(l, rf))),
    }
}

/// One radius of a corner as declared: pt, or a percentage of the box's width or height.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Rad<'a> {
    Pt(f32),
    Pct(f32),
    /// An expression and the units its lengths are in.
    Calc(&'a schema::Calc, Units),
}

impl Rad<'_> {
    fn of(v: schema::LengthPercentage, rf: Units) -> Rad<'static> {
        match v {
            schema::LengthPercentage::Length(l) => Rad::Pt(len(l, rf)),
            schema::LengthPercentage::Percent(p) => Rad::Pct(p),
        }
    }

    fn resolve(self, side: f32) -> f32 {
        let v = match self {
            Rad::Pt(v) => v,
            Rad::Pct(p) => side * p / 100.0,
            Rad::Calc(c, units) => calc_at(c, units, side),
        };
        if v.is_finite() { v.max(0.0) } else { 0.0 }
    }
}

/// A `font-size` by an expression, in pt: its `em` and percentages are of the parent's font
/// size.
fn font_size_calc(c: &schema::Calc, parent: Units) -> f32 {
    let v = calc_at(c, parent, parent.em);
    if v.is_finite() { v.max(0.0) } else { 0.0 }
}

/// An expression in pt, its percentages of `basis`. The grammar keeps `env()` out of the
/// properties the core resolves this way; one that came is its fallback.
pub(crate) fn calc_at(c: &schema::Calc, units: Units, basis: f32) -> f32 {
    use schema::Calc as C;
    match c {
        C::Length(l) => len(*l, units),
        C::Percent(p) => basis * p / 100.0,
        C::Env { fallback, .. } => fallback.as_ref().map_or(0.0, |f| calc_at(f, units, basis)),
        C::Sum(v) => v.iter().map(|c| calc_at(c, units, basis)).sum(),
        C::Scale(e, k) => calc_at(e, units, basis) * k,
        C::Min(v) => v
            .iter()
            .map(|c| calc_at(c, units, basis))
            .reduce(f32::min)
            .unwrap_or(0.0),
        C::Max(v) => v
            .iter()
            .map(|c| calc_at(c, units, basis))
            .reduce(f32::max)
            .unwrap_or(0.0),
    }
}

/// The four corners in the order of their style codes: top-left, top-right, bottom-right,
/// bottom-left.
const CORNERS: [StyleProp; 4] = [
    StyleProp::BorderTopLeftRadius,
    StyleProp::BorderTopRightRadius,
    StyleProp::BorderBottomRightRadius,
    StyleProp::BorderBottomLeftRadius,
];

/// The declared radii of a corner (horizontal, vertical); `None` for another declaration.
fn radius_decl(d: &Decl, rf: Units) -> Option<(usize, (Rad<'_>, Rad<'_>))> {
    let (p, h, v) = match d {
        Decl::BorderTopLeftRadius(l)
        | Decl::BorderTopRightRadius(l)
        | Decl::BorderBottomRightRadius(l)
        | Decl::BorderBottomLeftRadius(l) => {
            let r = Rad::Pt(len(*l, rf));
            (d.prop(), r, r)
        }
        Decl::Radius(p, h, v) => (*p, Rad::of(*h, rf), Rad::of(*v, rf)),
        Decl::RadiusCalc(p, h, v) => (*p, Rad::Calc(h, rf), Rad::Calc(v, rf)),
        _ => return None,
    };
    let i = CORNERS.iter().position(|c| *c == p)?;
    Some((i, (h, v)))
}

/// Pre-parsed corner radii (top-left, top-right, bottom-right, bottom-left) for a single
/// `PaintInput`, computed once after `substitute_inherit` and `env.lens`.
#[derive(Clone, Debug, PartialEq)]
pub enum RadiiSpec {
    /// Every declared corner uses fixed lengths (no `%` or `calc()`).
    /// Each `Some((x, y))` is normalized (`x > 0 && y > 0`, else `(0.0, 0.0)`).
    Fixed {
        raw: [Option<(f32, f32)>; 4],
        min_w: f32,
        min_h: f32,
    },
    /// At least one declared corner depends on box size (`%` or `calc()`).
    Dynamic,
}

impl RadiiSpec {
    /// Whether `size` is finite and large enough that clamping factor `f == 1.0`.
    #[inline]
    pub fn is_unclamped(&self, size: (f32, f32)) -> bool {
        matches!(
            self,
            RadiiSpec::Fixed { min_w, min_h, .. }
                if size.0.is_finite()
                    && size.1.is_finite()
                    && size.0 >= *min_w
                    && size.1 >= *min_h
        )
    }

    /// Computes the 4 corner styles for a [`RadiiSpec::Fixed`] at `size`, using the same
    /// clamping and rounding as [`radii_for_size`].
    pub fn resolve_fixed(
        raw: &[Option<(f32, f32)>; 4],
        size: (f32, f32),
    ) -> [(StyleProp, Option<StyleValue>); 4] {
        let [a, b, c, d] = resolve_used_radii(raw, size);
        [
            (CORNERS[0], a),
            (CORNERS[1], b),
            (CORNERS[2], c),
            (CORNERS[3], d),
        ]
    }
}

/// Pre-parses the corner radii of `decls` once (resolving `inherit` and `env.lens`).
pub fn radii_spec(decls: &[Decl], parent: &Inherited, env: &PaintEnv) -> RadiiSpec {
    let decls = substitute_inherit(decls, parent);
    let mut spec: [Option<(Rad<'_>, Rad<'_>)>; 4] = [None; 4];
    for d in decls.iter() {
        if let Some((i, r)) = radius_decl(d, env.lens) {
            spec[i] = Some(r);
        }
    }
    let mut raw: [Option<(f32, f32)>; 4] = [None; 4];
    for (slot, s) in raw.iter_mut().zip(&spec) {
        if let Some((rh, rv)) = s {
            match (*rh, *rv) {
                (Rad::Pt(x), Rad::Pt(y)) => {
                    let x = if x.is_finite() { x.max(0.0) } else { 0.0 };
                    let y = if y.is_finite() { y.max(0.0) } else { 0.0 };
                    *slot = Some(if x > 0.0 && y > 0.0 {
                        (x, y)
                    } else {
                        (0.0, 0.0)
                    });
                }
                _ => return RadiiSpec::Dynamic,
            }
        }
    }
    let tl = raw[0].unwrap_or((0.0, 0.0));
    let tr = raw[1].unwrap_or((0.0, 0.0));
    let br = raw[2].unwrap_or((0.0, 0.0));
    let bl = raw[3].unwrap_or((0.0, 0.0));
    let min_w = (tl.0 + tr.0).max(bl.0 + br.0);
    let min_h = (tl.1 + bl.1).max(tr.1 + br.1);
    RadiiSpec::Fixed { raw, min_w, min_h }
}

fn resolve_used_radii(
    raw: &[Option<(f32, f32)>; 4],
    size: (f32, f32),
) -> [Option<StyleValue>; 4] {
    let (w, h) = (size.0.max(0.0), size.1.max(0.0));
    let r = [
        raw[0].unwrap_or((0.0, 0.0)),
        raw[1].unwrap_or((0.0, 0.0)),
        raw[2].unwrap_or((0.0, 0.0)),
        raw[3].unwrap_or((0.0, 0.0)),
    ];
    let [tl, tr, br, bl] = r;
    let mut f = 1.0f32;
    for (side, sum) in [
        (w, tl.0 + tr.0),
        (w, bl.0 + br.0),
        (h, tl.1 + bl.1),
        (h, tr.1 + br.1),
    ] {
        if sum > side {
            f = f.min(side / sum);
        }
    }
    // Clean numbers: a scaled radius is not sent again for a difference in the last bits;
    // any non-finite intermediate (e.g. huge percentage on a huge box) becomes 0.
    let clean = |v: f32| {
        let r = (v * f * 1024.0).round() / 1024.0;
        if r.is_finite() { r } else { 0.0 }
    };
    let mut out = [None, None, None, None];
    for (i, s) in raw.iter().enumerate() {
        if s.is_some() {
            let (x, y) = (clean(r[i].0), clean(r[i].1));
            out[i] = Some(if x == y {
                StyleValue::Number(x)
            } else {
                StyleValue::Pair(x, y)
            });
        }
    }
    out
}

/// The used radii of a box of `size`, for the corners that are
/// declared: percentages are of the box's width (horizontal) and height (vertical), and when
/// the radii of two corners on a side add up to more than the side, all are scaled down by
/// CSS's rule. A corner whose radii are equal is a `Number`, otherwise a `Pair`.
fn used_radii(spec: &[Option<(Rad<'_>, Rad<'_>)>; 4], size: (f32, f32)) -> [Option<StyleValue>; 4] {
    let (w, h) = (size.0.max(0.0), size.1.max(0.0));
    let mut raw: [Option<(f32, f32)>; 4] = [None; 4];
    for (slot, s) in raw.iter_mut().zip(spec) {
        if let Some((rh, rv)) = s {
            let (x, y) = (rh.resolve(w), rv.resolve(h));
            // A corner with a zero radius is square.
            *slot = Some(if x > 0.0 && y > 0.0 {
                (x, y)
            } else {
                (0.0, 0.0)
            });
        }
    }
    resolve_used_radii(&raw, size)
}

const BORDER_STYLES: [StyleProp; 4] = [
    StyleProp::BorderTopStyle,
    StyleProp::BorderRightStyle,
    StyleProp::BorderBottomStyle,
    StyleProp::BorderLeftStyle,
];

/// Dense index size covering all known [`StyleProp`] codes (`0..=195`, up to [`StyleProp::Runs`]).
const VALUE_SLOTS: usize = 224;

/// Computed visual values indexed by [`StyleProp::code`]: `at[code]` holds `position + 1` in
/// `list`, or `0` when absent. Codes `>= VALUE_SLOTS` (only `Unknown`) fall back to a linear scan.
struct Values {
    list: Vec<(StyleProp, StyleValue)>,
    at: [u16; VALUE_SLOTS],
}

impl Values {
    fn new() -> Self {
        Self {
            list: Vec::new(),
            at: [0; VALUE_SLOTS],
        }
    }

    fn into_list(self) -> Vec<(StyleProp, StyleValue)> {
        self.list
    }

    fn len(&self) -> usize {
        self.list.len()
    }

    #[inline]
    fn get(&self, p: StyleProp) -> Option<&StyleValue> {
        let code = usize::from(p.code());
        if let Some(&slot) = self.at.get(code) {
            if slot == 0 {
                None
            } else {
                Some(&self.list[usize::from(slot - 1)].1)
            }
        } else {
            self.list.iter().find(|(q, _)| *q == p).map(|(_, v)| v)
        }
    }

    /// Replaces `p` in place when present; a missing `Null` creates no entry (every reader takes a
    /// missing entry as `Null`, so shorthands that reset many longhands stay cheap).
    #[inline]
    fn set(&mut self, p: StyleProp, v: StyleValue) {
        let code = usize::from(p.code());
        if let Some(slot) = self.at.get_mut(code) {
            if *slot != 0 {
                self.list[usize::from(*slot - 1)].1 = v;
            } else if !matches!(v, StyleValue::Null) {
                debug_assert!(
                    !self.list.iter().any(|(q, _)| *q == p),
                    "duplicate style prop {p:?}"
                );
                let idx = self.list.len();
                self.list.push((p, v));
                *slot = u16::try_from(idx + 1).expect("computed values fit in u16");
            }
        } else {
            match self.list.iter_mut().find(|(q, _)| *q == p) {
                Some(slot) => slot.1 = v,
                None if matches!(v, StyleValue::Null) => {}
                None => self.list.push((p, v)),
            }
        }
    }

    #[inline]
    fn take(&mut self, p: StyleProp) -> Option<StyleValue> {
        let code = usize::from(p.code());
        let pos = if let Some(slot) = self.at.get_mut(code) {
            let pos = usize::from(*slot).checked_sub(1)?;
            *slot = 0;
            pos
        } else {
            self.list.iter().position(|(q, _)| *q == p)?
        };
        let (_, v) = self.list.swap_remove(pos);
        if let Some((moved, _)) = self.list.get(pos) {
            let mc = usize::from(moved.code());
            if let Some(mslot) = self.at.get_mut(mc) {
                *mslot = u16::try_from(pos + 1).expect("computed values fit in u16");
            }
        }
        Some(v)
    }

    #[cfg(test)]
    fn retain(&mut self, mut keep: impl FnMut(&(StyleProp, StyleValue)) -> bool) {
        let mut write = 0;
        for read in 0..self.list.len() {
            if keep(&self.list[read]) {
                if write != read {
                    self.list.swap(write, read);
                    let code = usize::from(self.list[write].0.code());
                    if let Some(slot) = self.at.get_mut(code) {
                        *slot = u16::try_from(write + 1).expect("computed values fit in u16");
                    }
                }
                write += 1;
            } else {
                let code = usize::from(self.list[read].0.code());
                if let Some(slot) = self.at.get_mut(code) {
                    *slot = 0;
                }
            }
        }
        self.list.truncate(write);
    }
}

/// The computed outline of a node from its declared values.
fn outline(computed: &mut Values, own_color: &StyleValue) {
    use schema::LineStyle as L;
    let style = match computed.get(StyleProp::OutlineStyle) {
        Some(StyleValue::Keyword(k)) => L::from_code(*k),
        _ => L::None,
    };
    let width = match computed.get(StyleProp::OutlineWidth) {
        Some(StyleValue::Number(w)) => *w,
        _ => MEDIUM,
    };
    let props = [
        StyleProp::OutlineWidth,
        StyleProp::OutlineStyle,
        StyleProp::OutlineColor,
        StyleProp::OutlineOffset,
    ];
    // An outline with a style and no width draws nothing, and is still sent: its width may
    // animate from there (a transition, key frames), and the host needs its style and color.
    if no_border(style) || !style.is_known() {
        for p in props {
            computed.take(p);
        }
        return;
    }
    computed.set(StyleProp::OutlineWidth, StyleValue::Number(width));
    let auto = computed
        .get(StyleProp::OutlineColor)
        .is_none_or(|c| *c == StyleValue::Null);
    if auto {
        computed.take(StyleProp::OutlineColor);
        if style != L::Auto {
            computed.set(StyleProp::OutlineColor, own_color.clone());
        }
    }
    if matches!(computed.get(StyleProp::OutlineOffset), Some(StyleValue::Number(o)) if *o == 0.0) {
        computed.take(StyleProp::OutlineOffset);
    }
}

const SIDES: [(StyleProp, StyleProp); 4] = [
    (StyleProp::BorderTopWidth, StyleProp::BorderTopColor),
    (StyleProp::BorderRightWidth, StyleProp::BorderRightColor),
    (StyleProp::BorderBottomWidth, StyleProp::BorderBottomColor),
    (StyleProp::BorderLeftWidth, StyleProp::BorderLeftColor),
];

/// The used radii of a box of `size` from its declarations in cascade order, for the corners
/// they declare, by [`CORNERS`]: what [`compute_visual`] gives for them, without the rest.
pub(crate) fn radii_of<'a>(
    decls: impl Iterator<Item = &'a Decl>,
    rf: Units,
    size: (f32, f32),
) -> [(StyleProp, Option<StyleValue>); 4] {
    let mut spec: [Option<(Rad<'_>, Rad<'_>)>; 4] = [None; 4];
    for d in decls {
        if let Some((i, r)) = radius_decl(d, rf) {
            spec[i] = Some(r);
        }
    }
    let [a, b, c, d] = used_radii(&spec, size);
    [
        (CORNERS[0], a),
        (CORNERS[1], b),
        (CORNERS[2], c),
        (CORNERS[3], d),
    ]
}

/// The styles a node of `def` takes, given its computed `styles`: its component's own, or the
impl Inherited {
    /// Whether `interpolate-size` is `allow-keywords` on the node.
    pub fn interpolates_keywords(&self) -> bool {
        self.interpolate_keywords
    }

    /// The computed `direction` (`ltr` or `rtl`) inherited by descendants.
    pub fn direction(&self) -> schema::Direction {
        self.direction
    }
}

/// A node's computed `color-scheme`: its last declaration, else its parent's (`initial` is
/// `normal`; `inherit`, `unset` and a value still pending are the parent's).
pub(crate) fn scheme_of(decls: &[Decl], parent: &Inherited) -> schema::SchemeAllow {
    decls
        .iter()
        .rev()
        .find_map(|d| match d {
            Decl::ColorScheme(a) => Some(*a),
            Decl::Wide(StyleProp::ColorScheme, schema::CssWide::Initial) => {
                Some(schema::SchemeAllow::Normal)
            }
            Decl::Wide(StyleProp::ColorScheme, _)
            | Decl::Pending {
                prop: StyleProp::ColorScheme,
                ..
            } => Some(parent.scheme),
            _ => None,
        })
        .unwrap_or(parent.scheme)
}

/// Whether a node of the cascaded declarations `decls` (substituted or not: a `color-scheme`
/// still pending is its parent's) is in the dark scheme under the preference `prefers_dark`:
/// its used color scheme (CSS Color Adjust 1 §2), which `light-dark()` picks by (CSS Color 5).
pub fn used_dark(decls: &[Decl], parent: &Inherited, prefers_dark: bool) -> bool {
    let pref = if prefers_dark {
        schema::ColorScheme::Dark
    } else {
        schema::ColorScheme::Light
    };
    scheme_of(decls, parent).used(pref) == schema::ColorScheme::Dark
}

/// Style 79 of a node: its computed scheme — `light`, `dark` or
/// `follow` — where it differs from its parent view's, else nothing: the view follows its
/// parent. It doesn't depend on the preference, so a system switch sends none.
pub(crate) fn with_scheme(
    styles: &mut Vec<(StyleProp, StyleValue)>,
    parent: &Inherited,
    own: &Inherited,
) {
    let code = StyleProp::ColorScheme.code();
    let at = styles.partition_point(|(p, _)| p.code() < code);
    let has = styles
        .get(at)
        .is_some_and(|(p, _)| *p == StyleProp::ColorScheme);
    let view = own.scheme.view();
    if view != parent.scheme.view() {
        let val = StyleValue::Keyword(view.code());
        if has {
            styles[at].1 = val;
        } else {
            styles.insert(at, (StyleProp::ColorScheme, val));
        }
    } else if has {
        styles.remove(at);
    }
}

/// The node's visual styles from the inherited values and its own declarations, and the
/// inherited values for its children. `paint` is the node's boxes after layout: without them the values
/// that need them (used radii, layers, clip path, transforms with percentages or an origin,
/// an indent in percent) are left out.
pub(crate) fn compute_visual(
    kind: NodeKind,
    decls: &[Decl],
    parent: &Inherited,
    env: &PaintEnv,
    paint: Option<&crate::paint::Paint<'_>>,
) -> (Vec<(StyleProp, StyleValue)>, Inherited) {
    if paint.is_none()
        && kind == NodeKind::Box
        && parent.has_no_box_output()
        && !decls.iter().any(decl_affects_paint)
    {
        let fast = (
            Vec::new(),
            Inherited {
                own: None,
                em: env.lens.em,
                ..parent.clone()
            },
        );
        #[cfg(debug_assertions)]
        {
            let full = compute_visual_full(kind, decls, parent, env, paint);
            debug_assert_eq!(
                fast, full,
                "compute_visual early-exit diverged from full path"
            );
        }
        return fast;
    }
    compute_visual_full(kind, decls, parent, env, paint)
}

fn compute_visual_full(
    kind: NodeKind,
    decls: &[Decl],
    parent: &Inherited,
    env: &PaintEnv,
    paint: Option<&crate::paint::Paint<'_>>,
) -> (Vec<(StyleProp, StyleValue)>, Inherited) {
    let decls = substitute_inherit(decls, parent);
    let decls: &[Decl] = &decls;
    let mut computed = Values::new();
    // The background's longhands and the transform properties: most nodes declare none, so
    // their state is made at the first.
    let mut ext: Option<Box<Extras<'_>>> = None;
    // Whether the node declares a border's width or style, an outline.
    let (mut bordered, mut outlined) = (false, false);
    let mut radii: [Option<(Rad<'_>, Rad<'_>)>; 4] = [None; 4];
    // `em` is the node's own font size, as layout has it (`env.lens.em`); in `font-size`
    // itself, the parent's (Units).
    let units = env.lens;
    let parent_units = Units {
        em: parent.em,
        ..units
    };
    computed.set(StyleProp::Color, parent.color.clone());
    computed.set(StyleProp::FontSize, parent.font_size.clone());
    computed.set(StyleProp::FontWeight, parent.font_weight.clone());
    computed.set(StyleProp::TextAlign, parent.text_align.clone());
    if parent.accent_color != StyleValue::Null {
        computed.set(StyleProp::AccentColor, parent.accent_color.clone());
    }
    if let Some(text) = &parent.text {
        for (p, v) in &text.0 {
            computed.set(*p, v.clone());
        }
    }
    // Whether the node itself declares one of the text styles, a decoration line, its color.
    let (mut text_set, mut line_set, mut line_color_set) = (false, false, false);
    // The styles whose last declaration is `currentcolor`, and the last `box-shadow`: both
    // wait for the node's computed `color`.
    let mut waiting: Vec<(StyleProp, schema::Color)> = Vec::new();
    let mut shadow_decl: Option<ShadowSrc<'_>> = None;
    // The node's own `text-shadow`: `Some(&[])` is `none` or `initial`.
    let mut text_shadow_decl: Option<&[schema::ShadowDecl]> = None;
    // `visibility`, `pointer-events`, `cursor` the node declares.
    let mut behaviour: [Option<u16>; 3] = [None; 3];
    let mut user_select: Option<schema::UserSelect> = None;
    let mut clip_decl: Option<&schema::ClipPath> = None;
    let mut clip_set = false;
    // `filter`, `backdrop-filter`: their colors wait for the node's `color`;
    // `isolation: isolate` flattens `preserve-3d`.
    let (mut filter_decl, mut backdrop_decl): (
        Option<&[schema::filter::FilterFn]>,
        Option<&[schema::filter::FilterFn]>,
    ) = (None, None);
    let mut isolated = false;
    // `color-scheme`, `direction` and `interpolate-size`, all inherited, in one pass over the declarations.
    let (mut scheme, mut direction, mut direction_set, mut interpolate_keywords) =
        (None, None, false, None);
    for d in decls.iter().rev() {
        match d {
            Decl::ColorScheme(_) | Decl::Wide(StyleProp::ColorScheme, _) => {
                scheme.get_or_insert_with(|| scheme_of(std::slice::from_ref(d), parent));
            }
            Decl::Pending {
                prop: StyleProp::ColorScheme,
                ..
            } => {
                scheme.get_or_insert(parent.scheme);
            }
            Decl::Direction(dir) if dir.is_known() => {
                if direction.is_none() {
                    direction = Some(*dir);
                    direction_set = true;
                }
            }
            Decl::Wide(StyleProp::Direction, w) => {
                if direction.is_none() {
                    direction = Some(match w {
                        schema::CssWide::Initial => schema::Direction::Ltr,
                        _ => parent.direction,
                    });
                    direction_set = matches!(w, schema::CssWide::Initial);
                }
            }
            Decl::Pending {
                prop: StyleProp::Direction,
                ..
            } => {
                direction.get_or_insert(parent.direction);
            }
            Decl::InterpolateSize(k) => {
                interpolate_keywords.get_or_insert(*k);
            }
            Decl::Wide(StyleProp::InterpolateSize, w) => {
                interpolate_keywords.get_or_insert(match w {
                    schema::CssWide::Initial => false,
                    _ => parent.interpolate_keywords,
                });
            }
            _ => {}
        }
        if scheme.is_some() && direction.is_some() && interpolate_keywords.is_some() {
            break;
        }
    }
    let scheme = scheme.unwrap_or(parent.scheme);
    let direction = direction.unwrap_or(parent.direction);
    let direction_explicit = direction_set || parent.direction_explicit;
    let interpolate_keywords = interpolate_keywords.unwrap_or(parent.interpolate_keywords);
    for d in decls {
        // The declarations that aren't plain values, in one match: the
        // background's longhands, `text-shadow`, `clip-path`, and whether a border or an
        // outline is declared.
        match d {
            Decl::Direction(_) => continue,
            Decl::Visibility(k) => {
                // `collapse` is `hidden`: there are no tables here.
                behaviour[0] = Some(match k {
                    schema::Visibility::Collapse => schema::Visibility::Hidden.code(),
                    k => k.code(),
                });
                continue;
            }
            Decl::PointerEvents(k) => {
                behaviour[1] = Some(k.code());
                continue;
            }
            Decl::Cursor(k) => {
                behaviour[2] = Some(k.code());
                continue;
            }
            Decl::UserSelect(k) => {
                user_select = Some(*k);
                continue;
            }
            Decl::Shadows(StyleProp::TextShadow, list) => {
                text_shadow_decl = Some(list);
                continue;
            }
            Decl::Filters(StyleProp::BackdropFilter, list) => {
                backdrop_decl = Some(list);
                continue;
            }
            Decl::Filters(_, list) => {
                filter_decl = Some(list);
                continue;
            }
            Decl::Isolation(i) => {
                isolated = *i;
                continue;
            }
            Decl::MaskImage(_)
            | Decl::MaskMode(_)
            | Decl::MaskRepeat(_)
            | Decl::MaskPosition(_)
            | Decl::MaskClip(_)
            | Decl::MaskOrigin(_)
            | Decl::MaskSize(_)
            | Decl::MaskComposite(_) => {
                ext.get_or_insert_default().mask.take_mask(d);
                continue;
            }
            Decl::ClipPath(c) => {
                (clip_decl, clip_set) = (c.as_ref(), true);
                continue;
            }
            Decl::Transform(_)
            | Decl::Transforms(..)
            | Decl::TransformOrigin(..)
            | Decl::TransformBox(_)
            | Decl::Perspective(_)
            | Decl::PerspectiveOrigin(_)
            | Decl::BackfaceVisibility(_)
            | Decl::TransformStyle(_) => {
                ext.get_or_insert_default().tf.take(d);
                continue;
            }
            Decl::BackgroundImage(_)
            | Decl::BackgroundSize(_)
            | Decl::BackgroundPositionX(_)
            | Decl::BackgroundPositionY(_)
            | Decl::BackgroundRepeat(_)
            | Decl::BackgroundOrigin(_)
            | Decl::BackgroundClip(_)
            | Decl::BackgroundBlendMode(_)
            | Decl::BackgroundAttachment(_) => {
                ext.get_or_insert_default().bg.take(d);
                continue;
            }
            Decl::BorderTopWidth(_)
            | Decl::BorderRightWidth(_)
            | Decl::BorderBottomWidth(_)
            | Decl::BorderLeftWidth(_)
            | Decl::BorderTopStyle(_)
            | Decl::BorderRightStyle(_)
            | Decl::BorderBottomStyle(_)
            | Decl::BorderLeftStyle(_) => bordered = true,
            Decl::OutlineWidth(_)
            | Decl::OutlineStyle(_)
            | Decl::OutlineColor(_)
            | Decl::OutlineOffset(_) => outlined = true,
            Decl::Wide(p, kw) => match p {
                StyleProp::Direction => continue,
                StyleProp::UserSelect => {
                    user_select = None;
                    continue;
                }
                StyleProp::Visibility | StyleProp::PointerEvents | StyleProp::Cursor => {
                    if *kw == schema::CssWide::Initial {
                        let i = match p {
                            StyleProp::Visibility => 0,
                            StyleProp::PointerEvents => 1,
                            _ => 2,
                        };
                        behaviour[i] = Some(0);
                    }
                    continue;
                }
                StyleProp::TextShadow => {
                    if *kw == schema::CssWide::Initial {
                        text_shadow_decl = Some(&[]);
                    }
                    continue;
                }
                StyleProp::ClipPath => {
                    (clip_decl, clip_set) = (None, true);
                    continue;
                }
                StyleProp::Filter => {
                    filter_decl = Some(&[]);
                    continue;
                }
                StyleProp::BackdropFilter => {
                    backdrop_decl = Some(&[]);
                    continue;
                }
                StyleProp::Isolation => {
                    isolated = false;
                    continue;
                }
                _ if crate::paint::is_extra(*p) => {
                    let e = ext.get_or_insert_default();
                    let _ = e.bg.take(d) || e.tf.take(d) || e.mask.take_mask(d);
                    continue;
                }
                _ if p.read_by_layout() && p.is_visual() => bordered = true,
                _ => {}
            },
            _ => {}
        }
        // `initial` on an inherited property: its value with no ancestor.
        if let Decl::Wide(p, schema::CssWide::Initial) = d
            && p.inherits()
        {
            computed.set(*p, initial_inherited(*p));
            text_set |= p.code() >= StyleProp::LineHeight.code();
            line_set |= *p == StyleProp::TextDecorationLine;
            line_color_set |= *p == StyleProp::TextDecorationColor;
            continue;
        }
        if let Some((i, r)) = radius_decl(d, units) {
            radii[i] = Some(r);
        } else if let Decl::BoxShadow(list) = d {
            shadow_decl = Some(ShadowSrc::Plain(list));
        } else if let Decl::Shadows(StyleProp::BoxShadow, list) = d {
            shadow_decl = Some(ShadowSrc::Calc(list));
        } else if let Decl::FontSize(schema::FontSize::Length(l)) = d {
            let pt = len(*l, parent_units).max(0.0);
            computed.set(StyleProp::FontSize, StyleValue::Number(pt));
        } else if let Decl::Calc(StyleProp::FontSize, c) = d {
            let pt = font_size_calc(c, parent_units);
            computed.set(StyleProp::FontSize, StyleValue::Number(pt));
        } else if let Decl::FontWeight(
            w @ (schema::FontWeight::Bolder | schema::FontWeight::Lighter),
        ) = d
        {
            let weight = relative_weight(weight_of(&parent.font_weight), *w);
            computed.set(StyleProp::FontWeight, StyleValue::Number(weight));
        } else if let Some((p, v)) = visual_value(d, units) {
            if p.takes_color() {
                waiting.retain(|(q, _)| *q != p);
                if let Some(c) = waiting_color(d) {
                    if p == StyleProp::Color {
                        // `currentcolor` in `color` is the inherited color.
                        computed.set(
                            p,
                            crate::colors::resolve(c, &current_of(&parent.color)),
                        );
                        continue;
                    }
                    waiting.push((p, c.clone()));
                }
            }
            text_set |= p.code() >= StyleProp::LineHeight.code() && p.inherits();
            line_set |= p == StyleProp::TextDecorationLine;
            line_color_set |= p == StyleProp::TextDecorationColor;
            computed.set(p, v);
        }
    }
    if let Some(paint) = paint
        && radii.iter().any(Option::is_some)
    {
        for (p, v) in CORNERS.into_iter().zip(used_radii(&radii, paint.geom.size)) {
            if let Some(v) = v {
                computed.set(p, v);
            }
        }
    }
    let own_color = computed
        .get(StyleProp::Color)
        .cloned()
        .unwrap_or_else(|| parent.color.clone());
    // What `currentcolor` is: the node's color, or the initial one when no ancestor declares
    // one — the platform's label color.
    let current = current_of(&own_color);
    for (p, c) in waiting {
        computed.set(p, crate::colors::resolve(&c, &current));
    }
    if let Some(list) = shadow_decl
        && let Some(v) = shadows(list, units, &current)
    {
        computed.set(StyleProp::BoxShadow, v);
    }
    for (p, list) in [
        (StyleProp::Filter, filter_decl),
        (StyleProp::BackdropFilter, backdrop_decl),
    ] {
        if let Some(list) = list {
            computed.set(p, filters(list, units, &current));
        }
    }
    // `text-shadow` inherits as declared, its `currentcolor` the color of each element.
    let text_shadow = match text_shadow_decl {
        Some(list) => (!list.is_empty()).then(|| {
            Arc::new(
                list.iter()
                    .map(|s| InhShadow {
                        x: calc_at(&s.x, units, 0.0),
                        y: calc_at(&s.y, units, 0.0),
                        blur: calc_at(&s.blur, units, 0.0).max(0.0),
                        color: if crate::colors::waits_for_color(&s.color) {
                            InhColor::Current(s.color.clone())
                        } else {
                            InhColor::Value(crate::colors::resolve(&s.color, &StyleValue::Null))
                        },
                    })
                    .collect::<Vec<_>>(),
            )
        }),
        None => parent.text_shadow.clone(),
    };
    if let Some(list) = &text_shadow {
        let computed_list: Vec<crate::value::Shadow> = list
            .iter()
            .map(|s| crate::value::Shadow {
                x: s.x,
                y: s.y,
                blur: s.blur,
                spread: 0.0,
                inset: false,
                color: shadow_color(&match &s.color {
                    InhColor::Value(v) => v.clone(),
                    InhColor::Current(c) => crate::colors::resolve(c, &current),
                }),
            })
            .collect();
        if let Some(v) = StyleValue::shadows(&computed_list) {
            computed.set(StyleProp::TextShadow, v);
        }
    }
    // `visibility`, `pointer-events`, `cursor` inherit; the host gets each view's used value.
    // `user-select: auto` is the parent's `none` or `all`, else `text` (CSS UI 4 §6.1).
    let parent_select = parent.behaviour[3];
    let select = match user_select {
        None | Some(schema::UserSelect::Auto) => {
            if parent_select == schema::UserSelect::All.code()
                || parent_select == schema::UserSelect::None.code()
            {
                parent_select
            } else {
                schema::UserSelect::Text.code()
            }
        }
        Some(schema::UserSelect::Contain) => schema::UserSelect::Text.code(),
        Some(k) => k.code(),
    };
    let behaviour: [u16; 4] = std::array::from_fn(|i| match i {
        3 => select,
        _ => behaviour[i].unwrap_or(parent.behaviour[i]),
    });
    for (p, code) in [
        StyleProp::Visibility,
        StyleProp::PointerEvents,
        StyleProp::Cursor,
        StyleProp::UserSelect,
    ]
    .into_iter()
    .zip(behaviour)
    {
        if code != 0 {
            computed.set(p, StyleValue::Keyword(code));
        }
    }
    // `clip-path`: a path after layout.
    if clip_set && let (Some(c), Some(paint)) = (clip_decl, paint) {
        let radius = |p: StyleProp| match computed.get(p) {
            Some(StyleValue::Number(r)) => (*r, *r),
            Some(StyleValue::Pair(h, v)) => (*h, *v),
            _ => (0.0, 0.0),
        };
        let path = crate::paint::clip_path(c, &paint.geom, CORNERS.map(radius), units);
        computed.set(StyleProp::ClipPath, StyleValue::Path(std::sync::Arc::new(path)));
    }
    // Transforms: against the reference box; `preserve-3d` is `flat` on a view whose
    // content is flattened — an `opacity` below 1, a `clip-path`, a clipping `overflow`.
    if let Some(ext) = &ext {
        // CSS Transforms 2's grouping properties: what flattens the content into one image.
        let grouping = clip_decl.is_some()
            || isolated
            || filter_decl.is_some_and(|f| !f.is_empty())
            || ext.mask.has_images()
            || matches!(computed.get(StyleProp::Opacity), Some(StyleValue::Number(o)) if *o < 1.0)
            || matches!(computed.get(StyleProp::MixBlendMode), Some(v) if *v != StyleValue::Null);
        for (p, v) in ext.tf.values(units, paint, grouping) {
            computed.set(p, v);
        }
        // The background's layers: after layout; a color that paints into a box other
        // than the border box is the bottom layer.
        let bg = &ext.bg;
        let clip = bg.color_clip();
        let color = (clip != schema::BgBox::BorderBox)
            .then(|| computed.get(StyleProp::BackgroundColor).cloned())
            .flatten()
            .filter(|c| !matches!(c, StyleValue::Null | StyleValue::Rgba { a: 0, .. }));
        if color.is_some() {
            computed.take(StyleProp::BackgroundColor);
        }
        if (bg.has_images() || color.is_some())
            && let Some(paint) = paint
            && let Some(layers) = crate::paint::layers(
                bg,
                units,
                paint,
                &current,
                kind == NodeKind::Text,
                color.map(crate::paint::color_value),
            )
        {
            computed.set(StyleProp::BackgroundImage, crate::paint::value(Some(layers)));
        }
        // The mask's layers: after layout, in the border box.
        if ext.mask.has_images()
            && let Some(paint) = paint
            && let Some(layers) =
                crate::paint::layers(&ext.mask, units, paint, &current, false, None)
        {
            computed.set(StyleProp::MaskImage, crate::paint::value(Some(layers)));
        }
    }
    // `border-style: none` is the initial value: a side without a style has no width,
    // and `solid`, the host's own, is not sent.
    for (i, (width, _)) in SIDES.into_iter().enumerate() {
        if !bordered {
            break;
        }
        let style = BORDER_STYLES[i];
        let st = match computed.get(style) {
            Some(StyleValue::Keyword(k)) => schema::LineStyle::from_code(*k),
            _ => schema::LineStyle::None,
        };
        if no_border(st) {
            computed.take(width);
            computed.take(style);
        } else {
            if st == schema::LineStyle::Solid {
                computed.take(style);
            }
            if !matches!(computed.get(width), Some(StyleValue::Number(_))) {
                computed.set(width, StyleValue::Number(MEDIUM));
            }
        }
        // A width of 0 is the host's own too (`null`).
        if !matches!(computed.get(width), Some(StyleValue::Number(w)) if *w > 0.0) {
            computed.take(style);
            computed.take(width);
        }
    }
    // An outline: nothing without a style; `medium` without a width; a color of `auto`
    // is the node's color, except for the platform's focus ring, which has its own.
    if outlined {
        outline(&mut computed, &current);
    }
    // A border color goes only with a non-zero width; unset, it is `currentcolor`.
    for (width, side_color) in SIDES {
        let drawn = matches!(computed.get(width), Some(StyleValue::Number(w)) if *w > 0.0);
        if drawn {
            if computed.get(side_color).is_none() {
                computed.set(side_color, current.clone());
            }
        } else {
            computed.take(side_color);
        }
    }
    // A decoration's color and style go with a line. The color a line is
    // declared with — the node's own text color when it gives none — is what the texts below
    // inherit, as a browser draws a box's decoration through its descendants in the box's
    // color.
    let line = computed
        .get(StyleProp::TextDecorationLine)
        .cloned()
        .unwrap_or(StyleValue::Null);
    if line == StyleValue::Null {
        let before = computed.len();
        computed.take(StyleProp::TextDecorationColor);
        computed.take(StyleProp::TextDecorationStyle);
        computed.take(StyleProp::TextDecorationThickness);
        text_set |= computed.len() != before;
    } else {
        let color = computed
            .get(StyleProp::TextDecorationColor)
            .cloned()
            .unwrap_or(StyleValue::Null);
        if !line_color_set && (line_set || color == StyleValue::Null) && color != current {
            computed.set(StyleProp::TextDecorationColor, current.clone());
            text_set = true;
        }
    }
    let text = if text_set {
        let unchanged = {
            let expected = parent.text.as_deref().map_or(&[][..], |t| t.0.as_slice());
            let mut iter = expected.iter();
            let mut same = true;
            for &p in &TEXT_PROPS {
                if let Some(v) = computed.get(p)
                    && *v != StyleValue::Null
                {
                    if iter.next().is_none_or(|(ep, ev)| *ep != p || ev != v) {
                        same = false;
                        break;
                    }
                }
            }
            same && iter.next().is_none()
        };
        if unchanged {
            parent.text.clone()
        } else {
            let mut values: Vec<(StyleProp, StyleValue)> = Vec::new();
            for &p in &TEXT_PROPS {
                if let Some(v) = computed.get(p)
                    && *v != StyleValue::Null
                {
                    values.push((p, v.clone()));
                }
            }
            (!values.is_empty()).then(|| Arc::new(TextInherited(values)))
        }
    } else {
        parent.text.clone()
    };
    let own = own_for_children(decls, units.em);
    let inherited = Inherited {
        text,
        scheme,
        direction,
        direction_explicit,
        interpolate_keywords,
        color: own_color,
        font_size: computed
            .get(StyleProp::FontSize)
            .cloned()
            .unwrap_or_else(|| parent.font_size.clone()),
        font_weight: computed
            .get(StyleProp::FontWeight)
            .cloned()
            .unwrap_or_else(|| parent.font_weight.clone()),
        text_align: computed
            .get(StyleProp::TextAlign)
            .cloned()
            .unwrap_or_else(|| parent.text_align.clone()),
        accent_color: computed
            .get(StyleProp::AccentColor)
            .cloned()
            .unwrap_or_else(|| parent.accent_color.clone()),
        text_shadow,
        behaviour,
        selection_disabled: match user_select {
            None | Some(schema::UserSelect::Auto) => parent.selection_disabled,
            Some(k) => k == schema::UserSelect::None,
        },
        em: units.em,
        own,
    };
    let mask = kind.accepted_mask(|p| computed.get(p));
    let mut out: Vec<(StyleProp, StyleValue)> = Vec::new();
    for (p, v) in computed.into_list() {
        if !mask_has(&mask, p) || v == StyleValue::Null {
            continue;
        }
        let v = match (p, v) {
            // Only `break-spaces` goes to the host: the other values don't change a `Text` yet
            // (the compiler warns).
            (StyleProp::WhiteSpaceCollapse, v)
                if v != StyleValue::Keyword(schema::WhiteSpaceCollapse::BreakSpaces.code()) =>
            {
                continue;
            }
            // An indent: pt, `hanging`, `each-line`; a percentage is of the content box's width,
            // after layout.
            (StyleProp::TextIndent, StyleValue::Numbers(n)) if n.len() >= 4 => {
                let v = if n[3] == 0.0 {
                    n[0]
                } else {
                    let Some(paint) = paint else {
                        continue;
                    };
                    let g = paint.geom;
                    let w = g.size.0 - g.border[1] - g.border[3] - g.padding[1] - g.padding[3];
                    let w = w.max(0.0);
                    if n[3] == 2.0 {
                        eval_encoded(&mut n[4..].iter().copied(), w)
                            .filter(|v| v.is_finite())
                            .unwrap_or(0.0)
                    } else {
                        w * n[0] / 100.0
                    }
                };
                StyleValue::Numbers(Arc::from([v, n[1], n[2]]))
            }
            (_, v) => v,
        };
        out.push((p, v));
    }
    if out.len() > 1 {
        out.sort_unstable_by_key(|(p, _)| p.code());
    }
    if mask_has(&mask, StyleProp::ColorScheme) {
        with_scheme(&mut out, parent, &inherited);
    }
    if direction_explicit && mask_has(&mask, StyleProp::Direction) {
        out.push((StyleProp::Direction, StyleValue::Keyword(direction.code())));
    }
    (out, inherited)
}

/// [`radii_of`] with the node's `inherit` taken from its parent.
pub(crate) fn radii_for_size(
    decls: &[Decl],
    parent: &Inherited,
    env: &PaintEnv,
    size: (f32, f32),
) -> [(StyleProp, Option<StyleValue>); 4] {
    let decls = substitute_inherit(decls, parent);
    radii_of(decls.iter(), env.lens, size)
}

#[cfg(test)]
mod values_tests {
    use super::*;

    #[test]
    fn value_slots_cover_all_known_style_props() {
        for p in StyleProp::ALL {
            assert!(
                usize::from(p.code()) < VALUE_SLOTS,
                "StyleProp::{p:?} code {} exceeds VALUE_SLOTS ({VALUE_SLOTS})",
                p.code()
            );
        }
    }

    #[test]
    fn values_index_preserves_set_take_retain_and_unknown_fallback() {
        let mut v = Values::new();
        // Missing Null does not create an entry.
        v.set(StyleProp::Opacity, StyleValue::Null);
        assert_eq!(v.len(), 0);
        assert_eq!(v.get(StyleProp::Opacity), None);

        // Set and replace in place (including replacing with Null).
        v.set(StyleProp::Opacity, StyleValue::Number(0.5));
        v.set(StyleProp::Color, StyleValue::Rgba { r: 1, g: 2, b: 3, a: 255 });
        v.set(StyleProp::BorderTopWidth, StyleValue::Number(2.0));
        assert_eq!(v.len(), 3);
        v.set(StyleProp::Opacity, StyleValue::Null);
        assert_eq!(v.len(), 3);
        assert_eq!(v.get(StyleProp::Opacity), Some(&StyleValue::Null));

        // Take compacts with swap_remove and keeps the moved entry's slot valid.
        assert_eq!(v.take(StyleProp::Opacity), Some(StyleValue::Null));
        assert_eq!(v.get(StyleProp::Opacity), None);
        assert_eq!(
            v.get(StyleProp::BorderTopWidth),
            Some(&StyleValue::Number(2.0))
        );
        assert_eq!(
            v.get(StyleProp::Color),
            Some(&StyleValue::Rgba { r: 1, g: 2, b: 3, a: 255 })
        );

        // Unknown prop (>= 196) falls back to linear scan.
        let unk = StyleProp::Unknown(300);
        v.set(unk, StyleValue::Null);
        assert_eq!(v.get(unk), None);
        v.set(unk, StyleValue::Int(7));
        assert_eq!(v.get(unk), Some(&StyleValue::Int(7)));
        v.set(unk, StyleValue::Int(9));
        assert_eq!(v.get(unk), Some(&StyleValue::Int(9)));

        // Retain compacts and rewrites affected slots.
        v.retain(|(p, _)| *p != StyleProp::Color);
        assert_eq!(v.get(StyleProp::Color), None);
        assert_eq!(
            v.get(StyleProp::BorderTopWidth),
            Some(&StyleValue::Number(2.0))
        );
        assert_eq!(v.get(unk), Some(&StyleValue::Int(9)));
        assert_eq!(v.take(unk), Some(StyleValue::Int(9)));
        assert_eq!(v.get(unk), None);
        assert_eq!(v.len(), 1);
    }

    #[test]
    fn run_styles_are_sorted_by_code() {
        assert!(
            RUN.windows(2).all(|w| w[0].code() < w[1].code()),
            "RUN must be strictly sorted by property code"
        );
    }

    #[test]
    fn with_scheme_inserts_replaces_and_removes_in_order() {
        let light = Inherited {
            scheme: schema::SchemeAllow::Light,
            ..Inherited::root(16.0)
        };
        let dark = Inherited {
            scheme: schema::SchemeAllow::Dark,
            ..Inherited::root(16.0)
        };
        let mut styles = vec![
            (StyleProp::Color, StyleValue::Rgba { r: 0, g: 0, b: 0, a: 255 }),
            (StyleProp::Visibility, StyleValue::Keyword(1)),
        ];
        with_scheme(&mut styles, &light, &dark);
        assert_eq!(
            styles.iter().map(|(p, _)| *p).collect::<Vec<_>>(),
            vec![StyleProp::Color, StyleProp::ColorScheme, StyleProp::Visibility]
        );
        assert_eq!(
            styles[1].1,
            StyleValue::Keyword(schema::SchemeAllow::Dark.view().code())
        );

        // Replacing an existing entry keeps sorted order and updates value.
        let follow = Inherited::root(16.0);
        with_scheme(&mut styles, &light, &follow);
        assert_eq!(
            styles.iter().map(|(p, _)| *p).collect::<Vec<_>>(),
            vec![StyleProp::Color, StyleProp::ColorScheme, StyleProp::Visibility]
        );
        assert_eq!(
            styles[1].1,
            StyleValue::Keyword(schema::SchemeAllow::LightDark.view().code())
        );

        // Matching parent removes the entry.
        with_scheme(&mut styles, &dark, &dark);
        assert_eq!(
            styles.iter().map(|(p, _)| *p).collect::<Vec<_>>(),
            vec![StyleProp::Color, StyleProp::Visibility]
        );
    }

    #[test]
    fn own_for_children_dedups_repeated_properties_in_cascade_last_order() {
        let decls = vec![
            Decl::BackgroundColor(schema::Color::rgb(1, 0, 0)),
            Decl::BorderTopWidth(schema::Length {
                value: 1.0,
                unit: schema::LengthUnit::Em,
            }),
            Decl::Color(schema::Color::rgb(9, 9, 9)), // inherited: excluded
            Decl::BackgroundColor(schema::Color::rgb(2, 0, 0)),
            Decl::Opacity(0.5),
            Decl::BorderTopWidth(schema::Length {
                value: 2.0,
                unit: schema::LengthUnit::Em,
            }),
            Decl::BorderLeftColor(schema::Color::rgb(0, 3, 0)),
            Decl::Opacity(0.8),
        ];
        let own = own_for_children(&decls, 10.0).expect("kept declarations");
        assert_eq!(
            own.as_ref(),
            &[
                Decl::BackgroundColor(schema::Color::rgb(2, 0, 0)),
                Decl::BorderTopWidth(schema::Length::px(20.0)),
                Decl::BorderLeftColor(schema::Color::rgb(0, 3, 0)),
                Decl::Opacity(0.8),
            ]
        );
        // Layout-only declarations produce None.
        assert!(own_for_children(&[Decl::Width(schema::Dimension::Auto)], 16.0).is_none());
    }

    #[test]
    fn text_props_are_sorted_by_code() {
        assert!(
            TEXT_PROPS.windows(2).all(|w| w[0].code() < w[1].code()),
            "TEXT_PROPS must be strictly sorted by property code"
        );
    }

    #[test]
    fn inherited_text_reuses_parent_arc_and_supports_binary_search() {
        let env = PaintEnv {
            lens: css_values::Lens::rf(16.0),
        };
        let parent_decls = vec![
            Decl::LineHeight(schema::LineHeight::Number(1.5)),
            Decl::LetterSpacing(Some(schema::Length::px(2.0))),
            Decl::TextWrapMode(schema::TextWrapMode::Nowrap),
            Decl::TabSize(schema::TabSize::Spaces(4.0)),
            Decl::WordSpacing(Some(schema::Length::px(3.0))),
        ];
        let (_, parent_inh) =
            compute_visual(NodeKind::Box, &parent_decls, &Inherited::root(16.0), &env, None);
        assert!(parent_inh.nowrap());
        assert_eq!(
            parent_inh.text_metric(StyleProp::LineHeight),
            StyleValue::Em(1.5)
        );
        assert_eq!(
            parent_inh.text_metric(StyleProp::LetterSpacing),
            StyleValue::Number(2.0)
        );
        assert_eq!(
            parent_inh.text_metric(StyleProp::WordSpacing),
            StyleValue::Number(3.0)
        );
        assert_eq!(
            parent_inh.text_metric(StyleProp::FontSize),
            StyleValue::Number(16.0)
        );
        assert_eq!(
            parent_inh.text_metric(StyleProp::Hyphens),
            StyleValue::Null
        );

        // Child re-declaring identical text property reuses parent's Arc and equals parent Inherited.
        let same_child_decls = vec![Decl::LineHeight(schema::LineHeight::Number(1.5))];
        let (_, child_same) =
            compute_visual(NodeKind::Box, &same_child_decls, &parent_inh, &env, None);
        assert_eq!(child_same, parent_inh);
        assert!(Arc::ptr_eq(
            parent_inh.text.as_ref().unwrap(),
            child_same.text.as_ref().unwrap()
        ));

        // Child resetting text-wrap-mode to wrap clears nowrap and produces distinct Inherited.
        let wrap_decls = vec![Decl::TextWrapMode(schema::TextWrapMode::Wrap)];
        let (_, child_wrap) =
            compute_visual(NodeKind::Box, &wrap_decls, &parent_inh, &env, None);
        assert!(!child_wrap.nowrap());
        assert_ne!(child_wrap, parent_inh);
        assert_eq!(
            child_wrap.text_metric(StyleProp::LineHeight),
            StyleValue::Em(1.5)
        );
    }

    #[test]
    fn used_radii_stays_finite_on_extreme_percentages_and_sizes() {
        let huge_pct = schema::LengthPercentage::Percent(1e38);
        let decls = vec![
            Decl::Radius(StyleProp::BorderTopLeftRadius, huge_pct, huge_pct),
            Decl::Radius(StyleProp::BorderTopRightRadius, huge_pct, huge_pct),
            Decl::Radius(StyleProp::BorderBottomRightRadius, huge_pct, huge_pct),
            Decl::Radius(StyleProp::BorderBottomLeftRadius, huge_pct, huge_pct),
        ];
        let units = css_values::Lens::rf(16.0);
        for (_, v) in radii_of(decls.iter(), units, (f32::MAX, 10.0)) {
            match v.expect("declared corner") {
                StyleValue::Number(r) => assert!(r.is_finite(), "non-finite radius {r}"),
                StyleValue::Pair(x, y) => {
                    assert!(x.is_finite() && y.is_finite(), "non-finite pair ({x}, {y})")
                }
                other => panic!("unexpected radius value {other:?}"),
            }
        }
        // Single huge finite corner that overflows `* 1024.0` also stays finite.
        let half = schema::LengthPercentage::Percent(50.0);
        let one = vec![Decl::Radius(StyleProp::BorderTopLeftRadius, half, half)];
        for (_, v) in radii_of(one.iter(), units, (f32::MAX, 10.0)) {
            if let Some(v) = v {
                match v {
                    StyleValue::Number(r) => assert!(r.is_finite()),
                    StyleValue::Pair(x, y) => assert!(x.is_finite() && y.is_finite()),
                    other => panic!("unexpected radius value {other:?}"),
                }
            }
        }
    }

    #[test]
    fn oversized_text_indent_calc_evaluates_percent_against_box_width() {
        // ~200 terms exceed MAX_LIST numbers in prefix form, which stays in Rust and resolves
        // against the content box width into a 3-number wire value.
        let mut terms: Vec<schema::Calc> = (0..200)
            .map(|_| schema::Calc::Length(schema::Length::px(1.0)))
            .collect();
        terms.push(schema::Calc::Percent(10.0));
        let calc = schema::Calc::Sum(terms);
        let decl = Decl::TextIndentCalc(calc, true, false);
        let env = PaintEnv {
            lens: css_values::Lens::rf(16.0),
        };
        let parent = Inherited::root(16.0);
        let paint = crate::paint::Paint {
            geom: crate::paint::Geom {
                size: (500.0, 100.0),
                border: [0.0; 4],
                padding: [0.0; 4],
                margin: [0.0; 4],
                clips: false,
                scale: 1.0,
            },
            images: &[],
        };
        let (styles, _) = compute_visual(NodeKind::Text, &[decl], &parent, &env, Some(&paint));
        let val = styles
            .iter()
            .find(|(p, _)| *p == StyleProp::TextIndent)
            .map(|(_, v)| v)
            .expect("text-indent style");
        let StyleValue::Numbers(n) = val else {
            panic!("expected Numbers, got {val:?}");
        };
        assert_eq!(&n[..], &[250.0, 1.0, 0.0]);
    }
}
