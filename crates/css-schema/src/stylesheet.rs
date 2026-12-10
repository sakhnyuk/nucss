//! The compiled stylesheet of an app.
//!
//! `css-compiler` compiles CSS source at build time into this form: rules with typed selectors, an
//! optional `@media` condition and typed longhand declarations. Custom properties, `var()` of
//! the author's properties and `light-dark()` are already resolved; only platform roles stay
//! roles. The core matches rules against nodes and computes the cascade.
//!
//! `StyleSheet`, `StyleRule` and `Selector` are closed structural types; declarations
//! and media features travel in envelopes, so a core skips the ones it doesn't know.

use serde::{Deserialize, Serialize};

use crate::depth::guarded;
use crate::{Component, ComponentId, Ext, Length, StyleDecl};

/// The compiled stylesheet of a bundle.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StyleSheet {
    /// In the order of the source: files in the order the compiler is given them, rules in text
    /// order.
    /// The index is the tie-breaker of the cascade.
    pub rules: Vec<StyleRule>,
    /// The `@media` conditions rules refer to by index.
    pub media: Vec<MediaQuery>,
    /// The `@container` conditions rules refer to by index.
    pub containers: Vec<ContainerCondition>,
    /// The registered custom properties: `@property` rules.
    pub properties: Vec<PropertyRule>,
    /// The image files its `url()`s name, by index: the files are the app's.
    pub images: Vec<crate::background::ImageInfo>,
    /// The `@keyframes` rules, in source order: a later one of a name wins
    /// over an earlier one of the same layer whose conditions hold.
    #[serde(default)]
    pub keyframes: Vec<KeyframesRule>,
}

/// An `@keyframes` rule.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeyframesRule {
    pub name: String,
    /// An index into [`StyleSheet::media`]: the `@media` blocks around it.
    pub media: Option<u16>,
    /// The cascade layer, as [`StyleRule::layer`].
    pub layer: Option<u16>,
    /// Its blocks in source order; a block may name several offsets.
    pub frames: Vec<KeyframeBlock>,
}

/// A block of `@keyframes`: its offsets and declarations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeyframeBlock {
    /// The offsets it names, 0 … 1 (`from` is 0, `to` 1, `30%` 0.3).
    pub offsets: Vec<f32>,
    /// Animatable styles, and `animation-timing-function` for the segment that starts here.
    pub decls: Vec<StyleDecl>,
    /// Declarations that hold under a condition of [`StyleSheet::media`] (`light-dark()`
    /// expanded at build time): applied over `decls` when it holds.
    pub conditional: Vec<(u16, Vec<StyleDecl>)>,
}

impl StyleSheet {
    /// The most rules a stylesheet may have; a core drops a larger one.
    pub const MAX_RULES: usize = 65_535;
    /// The most image files one stylesheet names.
    pub const MAX_IMAGES: usize = 4096;
}

/// One rule: a selector, its conditions, declarations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StyleRule {
    pub selector: Selector,
    /// An index into [`StyleSheet::media`]: the rule applies while it holds. Nested `@media`
    /// blocks (and `@supports`) are one `MediaQuery::All`.
    pub media: Option<u16>,
    /// An index into [`StyleSheet::containers`]: the rule applies while every query of it holds
    /// for its container.
    pub container: Option<u16>,
    /// The cascade layer: its rank, a later layer above an earlier one;
    /// `None` is the unlayered rules, above every layer.
    pub layer: Option<u16>,
    /// Inside `@starting-style`: the declarations give the start of an enter transition and the
    /// end of an exit, not the node's style.
    pub starting: bool,
    /// Inside `@-nuc-exit-style`: the declarations give where an exit animates to,
    /// not the node's style.
    #[serde(default)]
    pub exit: bool,
    /// The declarations are `!important` (nucss): a source rule's important declarations
    /// are a rule of their own, after its normal ones. In the cascade an important declaration
    /// beats every normal one, and among important ones an earlier layer beats a later one.
    #[serde(default)]
    pub important: bool,
    /// CSS longhands; shorthands were expanded at build time, except where a `var()` makes the
    /// value known only in the core (`Style::Pending`).
    pub decls: Vec<StyleDecl>,
    /// The custom properties the rule declares, each name once (the last declaration of it).
    pub custom: Vec<CustomDecl>,
}

/// A custom property declaration: `--brand: #0a84ff`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CustomDecl {
    /// With its two dashes: `--brand`.
    pub name: String,
    /// The value as the build read it; it may read other custom properties. A CSS-wide keyword
    /// alone (`inherit`, `initial`, `unset`, `revert`, `revert-layer`) means what it means in CSS.
    pub value: Vec<Component>,
}

/// A selector: the compound it styles, then the compounds to its left, each with
/// the combinator that joins it to the one on its right.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Selector {
    /// The subject: the node the rule styles.
    pub subject: Compound,
    /// Right to left: `.list > .row .title` is the subject `.title`, then `(Descendant, .row)`,
    /// then `(Child, .list)`.
    pub rest: Vec<(Combinator, Compound)>,
}

impl Selector {
    /// The most compounds a selector may have; a core drops a rule with more.
    pub const MAX_COMPOUNDS: usize = 32;
    /// The most classes a compound may have; a core drops a rule with more.
    pub const MAX_CLASSES: usize = 32;
    /// The deepest nesting of selector lists (`:is(:not(…))`); deeper never matches.
    pub const MAX_NESTING: u32 = 16;

    /// A selector of one compound.
    pub fn compound(subject: Compound) -> Self {
        Selector {
            subject,
            rest: Vec::new(),
        }
    }

    /// Whether whether it matches depends only on the node's own component, classes and being
    /// the root: one compound without pseudo-classes but states (the subset this version takes).
    pub fn is_simple(&self) -> bool {
        self.rest.is_empty() && self.subject.pseudo.is_empty()
    }

    /// CSS specificity `(b, c)`: classes, `:root` and pseudo-classes; then the type selectors.
    /// `:where()` counts nothing, `:is()`, `:not()` and `:has()` their most specific argument,
    /// `:nth-child(… of S)` one more than its most specific `S` (Selectors 4 §17).
    pub fn specificity(&self) -> (u32, u32) {
        self.specificity_at(0)
    }

    fn specificity_at(&self, depth: u32) -> (u32, u32) {
        let mut out = self.subject.specificity_at(depth);
        for (_, c) in &self.rest {
            let (b, t) = c.specificity_at(depth);
            out = (out.0.saturating_add(b), out.1.saturating_add(t));
        }
        out
    }

    fn list_specificity(list: &[Selector], depth: u32) -> (u32, u32) {
        if depth > Self::MAX_NESTING {
            return (0, 0);
        }
        list.iter()
            .map(|s| s.specificity_at(depth + 1))
            .max()
            .unwrap_or((0, 0))
    }
}

/// How a compound of a selector relates to the one on its right (Selectors 4 §16).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Combinator {
    /// `a b`: an ancestor.
    Descendant,
    /// `a > b`: the parent.
    Child,
    /// `a + b`: the previous sibling.
    Next,
    /// `a ~ b`: an earlier sibling.
    Later,
}

/// A compound selector: everything a node must be at once.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Compound {
    /// A type selector: `Button` is `core.button`. `None` matches any component.
    pub component: Option<ComponentId>,
    /// `:root`: the root node of the surface.
    pub root: bool,
    /// Class names, sorted and distinct; a node matches when it has all of them.
    pub classes: Vec<String>,
    /// [`State`] bits the node must be in. (A `u16` since `ENABLED` and `READ_WRITE`; postcard
    /// writes a value below 128 as the one byte a `u8` had, so earlier sheets keep their bytes.)
    pub states: u16,
    /// Structural and logical pseudo-classes. One this version doesn't know never
    /// matches, as CSS drops a selector it can't read.
    pub pseudo: Vec<Ext<Pseudo>>,
}

impl Compound {
    fn specificity_at(&self, depth: u32) -> (u32, u32) {
        let classes = u32::try_from(self.classes.len()).unwrap_or(u32::MAX);
        let mut b = classes
            .saturating_add(u32::from(self.root))
            .saturating_add(self.states.count_ones());
        let mut c = u32::from(self.component.is_some());
        for p in &self.pseudo {
            let (pb, pc) = match p.known() {
                Some(p) => p.specificity_at(depth),
                None => (1, 0),
            };
            b = b.saturating_add(pb);
            c = c.saturating_add(pc);
        }
        (b, c)
    }
}

/// A pseudo-class beyond the states.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Pseudo {
    /// `:first-child`, `:last-child`, `:only-child`.
    FirstChild,
    LastChild,
    OnlyChild,
    /// `:empty`: no child nodes.
    Empty,
    /// `:nth-child(an+b [of S])`: the node is the `an+b`-th of its parent's children, counting
    /// only those that match `of` when it has one.
    NthChild(Nth),
    /// `:nth-last-child(an+b [of S])`: counting from the last.
    NthLastChild(Nth),
    /// The `-of-type` forms, a type being a component: `:first-of-type`, `:last-of-type`,
    /// `:only-of-type`, `:nth-of-type()`, `:nth-last-of-type()`.
    FirstOfType,
    LastOfType,
    OnlyOfType,
    NthOfType(Nth),
    NthLastOfType(Nth),
    /// `:not(S, …)`: none of them.
    Not(#[serde(deserialize_with = "guarded")] Vec<Selector>),
    /// `:is(S, …)`: one of them.
    Is(#[serde(deserialize_with = "guarded")] Vec<Selector>),
    /// `:where(S, …)`: one of them, with no specificity.
    Where(#[serde(deserialize_with = "guarded")] Vec<Selector>),
    /// `:has(R, …)`: one of the relative selectors matches from the node.
    Has(#[serde(deserialize_with = "guarded")] Vec<Relative>),
    /// A pseudo-element at the end of the subject, `::placeholder`: the rule styles that
    /// part of the node, through `SetPartStyle`, not the node.
    Part(StylePart),
    /// An attribute selector: `[data-state="open" i]` (Selectors 4 §6). Its specificity is a
    /// class's.
    Attr(AttrSelector),
    /// `:dir(ltr)` (`true`) / `:dir(rtl)` (`false`) (Selectors 4 §7.1). Its specificity is a
    /// pseudo-class's.
    Dir(bool),
}

/// An attribute selector: the attribute, how its value is compared, with what.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttrSelector {
    /// ASCII lowercase, as an HTML document has attribute names: `data-state`.
    pub name: String,
    pub op: AttrOp,
    /// What `op` compares with; empty for [`AttrOp::Exists`].
    pub value: String,
    pub case: AttrCase,
}

/// How an attribute selector compares the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttrOp {
    /// `[a]`: the attribute is there.
    Exists,
    /// `[a=v]`.
    Equals,
    /// `[a~=v]`: one of its white-space-separated words is `v`.
    Includes,
    /// `[a|=v]`: `v`, or `v` followed by `-`.
    DashMatch,
    /// `[a^=v]`, `[a$=v]`, `[a*=v]`: starts with, ends with, contains (never an empty `v`).
    Prefix,
    Suffix,
    Substring,
}

/// An attribute selector's flag.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttrCase {
    /// No flag: the document's rule (values compare as written here).
    Default,
    /// `i`: ASCII case-insensitive.
    Insensitive,
    /// `s`: as written.
    Sensitive,
}

impl AttrSelector {
    /// Whether an attribute value `v` satisfies the selector.
    pub fn holds(&self, v: &str) -> bool {
        let want = self.value.as_str();
        let fold = self.case == AttrCase::Insensitive;
        let eq = |a: &str, b: &str| {
            if fold {
                a.eq_ignore_ascii_case(b)
            } else {
                a == b
            }
        };
        let starts = |a: &str, b: &str| a.len() >= b.len() && a.is_char_boundary(b.len()) && eq(&a[..b.len()], b);
        let ends = |a: &str, b: &str| {
            a.len() >= b.len() && a.is_char_boundary(a.len() - b.len()) && eq(&a[a.len() - b.len()..], b)
        };
        match self.op {
            AttrOp::Exists => true,
            AttrOp::Equals => eq(v, want),
            AttrOp::Includes => {
                !want.is_empty()
                    && !want.contains(is_css_space)
                    && v.split(is_css_space).any(|w| eq(w, want))
            }
            AttrOp::DashMatch => {
                eq(v, want) || (starts(v, want) && v.as_bytes().get(want.len()) == Some(&b'-'))
            }
            AttrOp::Prefix => !want.is_empty() && starts(v, want),
            AttrOp::Suffix => !want.is_empty() && ends(v, want),
            AttrOp::Substring => {
                !want.is_empty()
                    && if fold {
                        v.to_ascii_lowercase().contains(&want.to_ascii_lowercase())
                    } else {
                        v.contains(want)
                    }
            }
        }
    }
}

/// CSS's white space (CSS Syntax 3 §4.2): what separates the words of `~=`.
fn is_css_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}')
}

impl Pseudo {
    fn specificity_at(&self, depth: u32) -> (u32, u32) {
        match self {
            // A pseudo-element counts as a type (CSS Selectors 4).
            Pseudo::Part(_) => (0, 1),
            Pseudo::Not(l) | Pseudo::Is(l) => Selector::list_specificity(l, depth),
            Pseudo::Where(_) => (0, 0),
            Pseudo::Has(l) => l
                .iter()
                .map(|r| Selector::list_specificity(std::slice::from_ref(&r.selector), depth))
                .max()
                .unwrap_or((0, 0)),
            Pseudo::NthChild(n) | Pseudo::NthLastChild(n) => {
                let (b, c) =
                    n.of.as_deref()
                        .map_or((0, 0), |l| Selector::list_specificity(l, depth));
                (b.saturating_add(1), c)
            }
            _ => (1, 0),
        }
    }
}

/// `an+b`, and the selector list of `of S` (Selectors 4 §14.4).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Nth {
    pub a: i32,
    pub b: i32,
    #[serde(deserialize_with = "guarded")]
    pub of: Option<Vec<Selector>>,
}

impl Nth {
    /// Whether the 1-based `index` is one of `an+b` for some `n ≥ 0`.
    pub fn holds(&self, index: i64) -> bool {
        let (a, b) = (i64::from(self.a), i64::from(self.b));
        if a == 0 {
            return index == b;
        }
        let d = index - b;
        d % a == 0 && d / a >= 0
    }
}

/// A relative selector of `:has()`: a selector that starts at the node with a combinator
/// (`:has(> .x)`; a bare `:has(.x)` is `Descendant`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Relative {
    pub combinator: Combinator,
    /// Its compounds, right to left as in [`Selector`]: the last one is joined to the anchor by
    /// `combinator`.
    pub selector: Selector,
}

/// An `@container` condition of a rule: every query must hold, each for
/// its own container — the nearest ancestor size container, of that name when it names one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ContainerCondition {
    pub queries: Vec<ContainerQuery>,
}

/// One `@container name? (<condition>)`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContainerQuery {
    /// `container-name` the container must have; `None`: the nearest size container.
    pub name: Option<String>,
    /// Size features (`width`, `height`, `aspect-ratio`, `orientation`) read the container's
    /// content box; `MediaQuery::Style` reads its custom properties.
    pub condition: MediaQuery,
}

/// An `@property` rule: a registered custom property.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PropertyRule {
    pub name: String,
    /// Empty: `*`, any value.
    pub syntax: Vec<SyntaxTerm>,
    pub inherits: bool,
    /// What the property is when nothing declares it, or when a value doesn't fit `syntax`.
    pub initial: Option<Vec<Component>>,
}

/// One alternative of an `@property` syntax: a type and how many.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SyntaxTerm {
    pub ty: SyntaxType,
    pub multiplier: SyntaxMultiplier,
}

code_enum! {
    /// The data types an `@property` syntax takes.
    pub enum SyntaxType: u8 {
        Color = 0 => "color",
        Length = 1 => "length",
        LengthPercentage = 2 => "length-percentage",
        Number = 3 => "number",
        Integer = 4 => "integer",
        Percentage = 5 => "percentage",
        Angle = 6 => "angle",
        Time = 7 => "time",
        CustomIdent = 8 => "custom-ident",
        TransformList = 9 => "transform-list",
    }
}

code_enum! {
    /// One value, or a list: `<length>+` (space-separated), `<color>#` (comma-separated).
    pub enum SyntaxMultiplier: u8 {
        One = 0 => "one",
        Spaces = 1 => "+",
        Commas = 2 => "#",
    }
}

/// State pseudo-classes, as bits of [`Compound::states`] and of the states a host reports.
pub struct State;

impl State {
    /// `:pressed`: a touch or pointer that may become `press` is down on the view.
    pub const PRESSED: u16 = 1;
    /// `:focused`: the text field has the keyboard focus.
    pub const FOCUSED: u16 = 2;
    /// `:checked`: the toggle is on.
    pub const CHECKED: u16 = 4;
    /// `:disabled`: the node's `disabled` property is true. Evaluated by the core; never in a
    /// `SetStateStyle` record.
    pub const DISABLED: u16 = 8;
    /// `:hover`: a pointer is over the view. Switched by the host, like `:pressed`.
    pub const HOVER: u16 = 16;
    /// `:invalid`: the form control's `error` is a non-empty string. Evaluated by the
    /// core, as `:disabled`; never in a `SetStateStyle` record.
    pub const INVALID: u16 = 32;
    /// `:focus-within`: the element or one below it has the focus (nucss: evaluated by
    /// the engine from `FOCUSED` below).
    pub const FOCUS_WITHIN: u16 = 64;
    /// `:enabled`: a control (an element that can be disabled) that is not disabled. Evaluated by
    /// the engine from the node's element and flags.
    pub const ENABLED: u16 = 128;
    /// `:read-write`: an editable text field that is neither disabled nor read-only (`:read-only`
    /// is every other element). Evaluated by the engine.
    pub const READ_WRITE: u16 = 256;
    /// The states a host switches by itself.
    pub const HOST: u16 = Self::PRESSED | Self::FOCUSED | Self::CHECKED | Self::HOVER;
    /// The states the core evaluates, as conditions of the cascade.
    pub const CORE: u16 =
        Self::DISABLED | Self::INVALID | Self::FOCUS_WITHIN | Self::ENABLED | Self::READ_WRITE;
    /// Every state this version knows.
    pub const ALL: u16 = Self::HOST | Self::CORE;

    /// The pseudo-class of one bit: `pressed`.
    pub const fn name(bit: u16) -> Option<&'static str> {
        match bit {
            Self::PRESSED => Some("pressed"),
            Self::FOCUSED => Some("focused"),
            Self::CHECKED => Some("checked"),
            Self::DISABLED => Some("disabled"),
            Self::HOVER => Some("hover"),
            Self::INVALID => Some("invalid"),
            Self::FOCUS_WITHIN => Some("focus-within"),
            Self::ENABLED => Some("enabled"),
            Self::READ_WRITE => Some("read-write"),
            _ => None,
        }
    }
}

/// An `@media` condition. Closed; nesting is depth-guarded.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum MediaQuery {
    /// `a and b`: every part holds. Empty: always.
    All(#[serde(deserialize_with = "guarded")] Vec<MediaQuery>),
    /// `a, b` or `a or b`: one part holds. Empty: never.
    Any(#[serde(deserialize_with = "guarded")] Vec<MediaQuery>),
    Not(#[serde(deserialize_with = "guarded")] Box<MediaQuery>),
    /// A feature this version may not know: an unknown one is false, as in CSS.
    Feature(Ext<MediaFeature>),
    /// `@supports (prop: value)`: holds when the core knows every declaration — an older
    /// core decodes one it doesn't as unknown, and takes the other branch.
    Supports(Vec<StyleDecl>),
    /// `@container style(--x: value)`: the container's computed value of the custom
    /// property equals `value`; `None` (`style(--x)`): it has a value.
    Style {
        name: String,
        value: Option<Vec<Component>>,
    },
}

/// A media feature.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum MediaFeature {
    /// `prefers-color-scheme`.
    ColorScheme(ColorScheme),
    /// `prefers-contrast`.
    Contrast(Contrast),
    /// `prefers-reduced-motion: reduce` (true) or `no-preference` (false).
    ReducedMotion(bool),
    /// `min-width` / `width >=`: the surface's width (in `@container`, the container's).
    MinWidth(Length),
    /// `max-width` / `width <=`.
    MaxWidth(Length),
    /// `(platform: ios)` (an extension), from the engine's environment.
    Platform(Platform),
    /// `min-height` / `height >=`.
    MinHeight(Length),
    /// `max-height` / `height <=`.
    MaxHeight(Length),
    /// `min-aspect-ratio` / `aspect-ratio >=`: width divided by height.
    MinAspectRatio(f32),
    /// `max-aspect-ratio` / `aspect-ratio <=`.
    MaxAspectRatio(f32),
    /// `orientation`: `portrait` when the height is at least the width.
    Orientation(Orientation),
    /// `hover`: whether the primary pointer hovers (the window traits).
    Hover(Hover),
    /// `any-hover`.
    AnyHover(Hover),
    /// `pointer`: the primary pointer's accuracy.
    Pointer(Pointer),
    /// `any-pointer: fine`: some pointer is fine; `any-pointer: none`: there is none.
    AnyPointer(Pointer),
    /// `prefers-reduced-transparency: reduce` (true) or `no-preference` (false).
    ReducedTransparency(bool),
    /// `min-resolution` / `resolution >=`: the device's pixels per CSS pixel (`dppx`).
    MinResolution(f32),
    /// `max-resolution` / `resolution <=`.
    MaxResolution(f32),
}

code_enum! {
    /// The `orientation` feature.
    pub enum Orientation: u8 {
        Portrait = 0 => "portrait",
        Landscape = 1 => "landscape",
    }
}

code_enum! {
    /// `prefers-color-scheme` and the appearance input.
    pub enum ColorScheme: u8 {
        Light = 0 => "light",
        Dark = 1 => "dark",
    }
}

code_enum! {
    /// The keywords of style 79, `color-scheme` of a view: the
    /// scheme a subtree is forced into, or `follow` — the window's preference, which the host
    /// resolves itself, so a system switch reaches every view in the same frame.
    pub enum ViewScheme: u16 {
        Light = 0 => "light",
        Dark = 1 => "dark",
        Follow = 2 => "follow",
    }
}

code_enum! {
    /// The app's appearance setting (`WindowScheme`): the preference
    /// `prefers-color-scheme` and `env.scheme` read. `system` follows the platform's.
    pub enum SchemeSetting: u8 {
        System = 0 => "system",
        Light = 1 => "light",
        Dark = 2 => "dark",
    }
}

code_enum! {
    /// A part of a view styled on its own: CSS pseudo-elements.
    pub enum StylePart: u8 {
        /// `::placeholder` of a text field.
        Placeholder = 1 => "placeholder",
        /// `::selection` of a selectable text: its `background-color` tints the
        /// platform's highlight.
        Selection = 2 => "selection",
        /// `::slider-track` of a drawn toggle or slider (CSS Form Control Styling 1
        /// §4.4): the bar the thumb moves along.
        SliderTrack = 3 => "slider-track",
        /// `::slider-fill`: the part of the track before the thumb.
        SliderFill = 4 => "slider-fill",
        /// `::slider-thumb`: the knob.
        SliderThumb = 5 => "slider-thumb",
    }
}

impl StylePart {
    /// Whether a view of `component` has the part: a text field's placeholder, a text's
    /// selection, the slider parts of a toggle or a slider (which have them when drawn).
    pub const fn of(self, component: ComponentId) -> bool {
        use crate::catalog::component as c;
        const fn same(a: ComponentId, b: ComponentId) -> bool {
            a.catalog == b.catalog && a.index == b.index
        }
        match self {
            StylePart::Placeholder => same(component, c::TEXT_FIELD),
            StylePart::Selection => same(component, c::TEXT),
            StylePart::SliderTrack | StylePart::SliderFill | StylePart::SliderThumb => {
                same(component, c::TOGGLE) || same(component, c::SLIDER)
            }
            StylePart::Unknown(_) => false,
        }
    }

    /// Whether the part takes a style: a placeholder takes the
    /// styles of its text, a selection its colors. The one list the compiler,
    /// the builder's gate and the core read.
    pub const fn takes(self, p: crate::StyleProp) -> bool {
        use crate::StyleProp as S;
        let p = p.to_physical(false);
        match self {
            StylePart::Placeholder => matches!(
                p,
                S::Color
                    | S::Opacity
                    | S::FontSize
                    | S::FontWeight
                    | S::FontStyle
                    | S::FontFamily
                    | S::LineHeight
                    | S::LetterSpacing
                    | S::TextDecorationLine
                    | S::TextDecorationColor
                    | S::TextDecorationStyle
                    | S::TextTransform
            ),
            StylePart::Selection => matches!(p, S::Color | S::BackgroundColor),
            // The parts of a drawn toggle or slider: boxes the host lays out itself, so
            // the track's height and the thumb's size are theirs, resolved by the core to pt.
            StylePart::SliderTrack | StylePart::SliderFill | StylePart::SliderThumb => {
                let size = match self {
                    StylePart::SliderTrack => matches!(p, S::Height),
                    StylePart::SliderThumb => matches!(p, S::Width | S::Height | S::Transform),
                    _ => false,
                };
                size || matches!(
                    p,
                    S::BackgroundColor
                        | S::BackgroundImage
                        | S::Opacity
                        | S::BorderTopWidth
                        | S::BorderRightWidth
                        | S::BorderBottomWidth
                        | S::BorderLeftWidth
                        | S::BorderTopColor
                        | S::BorderRightColor
                        | S::BorderBottomColor
                        | S::BorderLeftColor
                        | S::BorderTopStyle
                        | S::BorderRightStyle
                        | S::BorderBottomStyle
                        | S::BorderLeftStyle
                        | S::BorderTopLeftRadius
                        | S::BorderTopRightRadius
                        | S::BorderBottomRightRadius
                        | S::BorderBottomLeftRadius
                        | S::CornerShape
                        | S::BoxShadow
                )
            }
            StylePart::Unknown(_) => false,
        }
    }
}

code_enum! {
    /// The `pointer` media feature and the window input of the same name:
    /// how accurate the primary pointer is.
    pub enum Pointer: u8 {
        None = 0 => "none",
        Coarse = 1 => "coarse",
        Fine = 2 => "fine",
    }
}

code_enum! {
    /// The `hover` media feature and its window input: whether the primary
    /// pointer can hover.
    pub enum Hover: u8 {
        None = 0 => "none",
        Hover = 1 => "hover",
    }
}

code_enum! {
    /// `prefers-contrast` and the appearance input.
    pub enum Contrast: u8 {
        NoPreference = 0 => "no-preference",
        More = 1 => "more",
        Less = 2 => "less",
    }
}

code_enum! {
    /// The `platform` media feature: the names of `env.platform`.
    pub enum Platform: u8 {
        Ios = 0 => "ios",
        Android = 1 => "android",
        Web = 2 => "web",
        Macos = 3 => "macos",
        Windows = 4 => "windows",
        Linux = 5 => "linux",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::component;
    use crate::{Color, ColorRole, Style};

    fn sample() -> StyleSheet {
        StyleSheet {
            rules: vec![
                StyleRule {
                    selector: Selector::compound(Compound {
                        component: Some(component::BUTTON),
                        classes: vec!["primary".into()],
                        states: State::PRESSED,
                        ..Compound::default()
                    }),
                    media: Some(0),
                    container: None,
                    layer: None,
                    starting: false,
                    exit: false,
                    important: false,
                    decls: vec![Ext::Known(Style::Opacity(0.5))],
                    custom: Vec::new(),
                },
                StyleRule {
                    selector: Selector::compound(Compound {
                        root: true,
                        ..Compound::default()
                    }),
                    media: None,
                    container: None,
                    layer: None,
                    starting: false,
                    exit: false,
                    important: false,
                    decls: vec![Ext::Known(Style::Color(Color::Role(ColorRole::Label)))],
                    custom: Vec::new(),
                },
            ],
            media: vec![MediaQuery::All(vec![
                MediaQuery::Feature(Ext::Known(MediaFeature::ColorScheme(ColorScheme::Dark))),
                MediaQuery::Not(Box::new(MediaQuery::Feature(Ext::Known(
                    MediaFeature::Platform(Platform::Android),
                )))),
            ])],
            containers: Vec::new(),
            properties: Vec::new(),
            images: Vec::new(),
            keyframes: Vec::new(),
        }
    }

    #[test]
    fn round_trips() {
        let s = sample();
        let bin = postcard::to_allocvec(&s).unwrap();
        assert_eq!(postcard::from_bytes::<StyleSheet>(&bin).unwrap(), s);
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<StyleSheet>(&json).unwrap(), s);
    }

    #[test]
    fn unknown_feature_decodes_as_unknown() {
        // A feature variant this version doesn't know, inside its envelope: `[3, len, 99, 0]`.
        let bytes = [3u8, 2, 99, 0];
        let q: MediaQuery = postcard::from_bytes(&bytes).unwrap();
        assert!(matches!(q, MediaQuery::Feature(Ext::Unknown(_))));
    }

    #[test]
    fn specificity() {
        let s = sample();
        assert_eq!(s.rules[0].selector.specificity(), (2, 1));
        assert_eq!(s.rules[1].selector.specificity(), (1, 0));
    }

    #[test]
    fn deep_queries_are_rejected() {
        // `Not` (variant 2) nested far beyond the limit.
        let bytes = vec![2u8; 100_000];
        crate::depth::reset();
        assert!(postcard::from_bytes::<MediaQuery>(&bytes).is_err());
        assert!(crate::depth::overflowed());
    }

    fn class(c: &str) -> Compound {
        Compound {
            classes: vec![c.into()],
            ..Compound::default()
        }
    }

    fn with(pseudo: Pseudo, base: Compound) -> Compound {
        Compound {
            pseudo: vec![Ext::Known(pseudo)],
            ..base
        }
    }

    #[test]
    fn specificity_of_complex_selectors_is_csss() {
        // `.list > .row .title`: three classes.
        let s = Selector {
            subject: class("title"),
            rest: vec![
                (Combinator::Descendant, class("row")),
                (Combinator::Child, class("list")),
            ],
        };
        assert_eq!(s.specificity(), (3, 0));
        // `:is(.a, .b.c) .d`: the most specific argument, then `.d`.
        let bc = Compound {
            classes: vec!["b".into(), "c".into()],
            ..Compound::default()
        };
        let is = Selector {
            subject: class("d"),
            rest: vec![(
                Combinator::Descendant,
                with(
                    Pseudo::Is(vec![Selector::compound(class("a")), Selector::compound(bc)]),
                    Compound::default(),
                ),
            )],
        };
        assert_eq!(is.specificity(), (3, 0));
        // `:where(.a .b) .c`: nothing for `:where`.
        let where_ = Selector {
            subject: class("c"),
            rest: vec![(
                Combinator::Descendant,
                with(
                    Pseudo::Where(vec![Selector {
                        subject: class("b"),
                        rest: vec![(Combinator::Descendant, class("a"))],
                    }]),
                    Compound::default(),
                ),
            )],
        };
        assert_eq!(where_.specificity(), (1, 0));
        // `Button:nth-child(2n of .x)`: one for the pseudo-class, one for `.x`, the type.
        let nth = Selector::compound(with(
            Pseudo::NthChild(Nth {
                a: 2,
                b: 0,
                of: Some(vec![Selector::compound(class("x"))]),
            }),
            Compound {
                component: Some(component::BUTTON),
                ..Compound::default()
            },
        ));
        assert_eq!(nth.specificity(), (2, 1));
        // `.row:has(> .badge)`, `:first-child`, and an unknown pseudo-class counts as one.
        let has = Selector::compound(Compound {
            pseudo: vec![
                Ext::Known(Pseudo::Has(vec![Relative {
                    combinator: Combinator::Child,
                    selector: Selector::compound(class("badge")),
                }])),
                Ext::Known(Pseudo::FirstChild),
                Ext::Unknown(vec![99]),
            ],
            ..class("row")
        });
        assert_eq!(has.specificity(), (4, 0));
        assert!(!has.is_simple() && Selector::compound(class("a")).is_simple());
    }

    #[test]
    fn nth_counts_as_css() {
        let n = |a, b| Nth { a, b, of: None };
        let odd: Vec<i64> = (1..10).filter(|i| n(2, 1).holds(*i)).collect();
        assert_eq!(odd, [1, 3, 5, 7, 9]);
        let first_three: Vec<i64> = (1..10).filter(|i| n(-1, 3).holds(*i)).collect();
        assert_eq!(first_three, [1, 2, 3]);
        assert!(n(0, 4).holds(4) && !n(0, 4).holds(8));
        let from_four: Vec<i64> = (1..7).filter(|i| n(1, 4).holds(*i)).collect();
        assert_eq!(from_four, [4, 5, 6]);
    }

    #[test]
    fn a_stylesheet_of_series_s8_round_trips() {
        let sheet = StyleSheet {
            rules: vec![StyleRule {
                selector: Selector {
                    subject: with(Pseudo::LastChild, class("title")),
                    rest: vec![(Combinator::Later, class("row"))],
                },
                media: Some(0),
                container: Some(0),
                layer: Some(2),
                starting: false,
                exit: false,
                important: false,
                decls: vec![
                    Ext::Known(Style::Wide(
                        crate::StyleProp::Color,
                        crate::CssWide::Inherit,
                    )),
                    Ext::Known(Style::Pending {
                        prop: crate::StyleProp::PaddingTop,
                        from: "padding".into(),
                        value: vec![Component::Function(
                            "var".into(),
                            vec![vec![Component::Ident("--pad".into())]],
                        )],
                    }),
                ],
                custom: vec![CustomDecl {
                    name: "--brand".into(),
                    value: vec![Component::Hash("0a84ff".into())],
                }],
            }],
            media: vec![MediaQuery::Supports(vec![Ext::Known(Style::Opacity(0.5))])],
            containers: vec![ContainerCondition {
                queries: vec![ContainerQuery {
                    name: Some("card".into()),
                    condition: MediaQuery::All(vec![
                        MediaQuery::Feature(Ext::Known(MediaFeature::MinWidth(Length::px(400.0)))),
                        MediaQuery::Style {
                            name: "--dense".into(),
                            value: Some(vec![Component::Ident("yes".into())]),
                        },
                    ]),
                }],
            }],
            properties: vec![PropertyRule {
                name: "--brand".into(),
                syntax: vec![SyntaxTerm {
                    ty: SyntaxType::Color,
                    multiplier: SyntaxMultiplier::One,
                }],
                inherits: true,
                initial: Some(vec![Component::Hash("000".into())]),
            }],
            images: vec![crate::ImageInfo {
                path: "img/hero.png".into(),
                scale: 2.0,
                width: 160.0,
                height: 90.0,
                ratio: 0.0,
            }],
            keyframes: vec![KeyframesRule {
                name: "pop".into(),
                media: Some(0),
                layer: None,
                frames: vec![KeyframeBlock {
                    offsets: vec![0.0, 0.3],
                    decls: vec![Ext::Known(Style::Opacity(0.5))],
                    conditional: vec![(0, vec![Ext::Known(Style::Opacity(1.0))])],
                }],
            }],
        };
        let bin = postcard::to_allocvec(&sheet).unwrap();
        assert_eq!(postcard::from_bytes::<StyleSheet>(&bin).unwrap(), sheet);
        let json = serde_json::to_string(&sheet).unwrap();
        assert_eq!(serde_json::from_str::<StyleSheet>(&json).unwrap(), sheet);
    }

    #[test]
    fn attribute_selectors_compare_as_selectors_4_says() {
        let a = |op, value: &str, case| AttrSelector {
            name: "data-x".into(),
            op,
            value: value.into(),
            case,
        };
        use AttrCase::{Default as D, Insensitive as I, Sensitive as S};
        use AttrOp::*;
        assert!(a(Exists, "", D).holds(""));
        assert!(a(Equals, "open", D).holds("open") && !a(Equals, "open", D).holds("Open"));
        assert!(a(Equals, "open", I).holds("OPEN") && !a(Equals, "open", S).holds("OPEN"));
        assert!(a(Includes, "b", D).holds("a b\tc") && !a(Includes, "b", D).holds("abc"));
        assert!(!a(Includes, "", D).holds("") && !a(Includes, "a b", D).holds("a b"));
        assert!(a(DashMatch, "en", D).holds("en") && a(DashMatch, "en", D).holds("en-US"));
        assert!(!a(DashMatch, "en", D).holds("english"));
        assert!(a(Prefix, "ab", D).holds("abc") && !a(Prefix, "", D).holds("abc"));
        assert!(a(Suffix, "bc", D).holds("abc") && a(Suffix, "BC", I).holds("abc"));
        assert!(a(Substring, "b", D).holds("abc") && a(Substring, "B", I).holds("abc"));
        assert!(!a(Substring, "", D).holds("abc") && !a(Suffix, "é", D).holds("abc"));
        // A class's specificity.
        let sel = Selector::compound(Compound {
            pseudo: vec![Ext::Known(Pseudo::Attr(a(Exists, "", D)))],
            ..Compound::default()
        });
        assert_eq!(sel.specificity(), (1, 0));
    }

    /// A state bit below 128 is one byte, as it was when `Compound::states` was a `u8`.
    #[test]
    fn state_bits_below_128_keep_their_bytes() {
        let c = Compound {
            states: State::FOCUS_WITHIN,
            ..Compound::default()
        };
        let bytes = postcard::to_allocvec(&c).unwrap();
        assert_eq!(bytes, [0, 0, 0, 64, 0]);
        let c = Compound {
            states: State::READ_WRITE,
            ..Compound::default()
        };
        assert_eq!(postcard::from_bytes::<Compound>(&postcard::to_allocvec(&c).unwrap()).unwrap(), c);
    }
}
