//! `@media` conditions against one environment ([`Env`], [`holds`], [`Sheet::condition_bits`]),
//! and `@container` queries against facts of a container the caller found
//! ([`container_query_holds`]).

use css_schema::{
    ColorScheme, Component, Contrast, Hover, Length, LengthUnit, MediaFeature, MediaQuery,
    Orientation, Platform, Pointer, Style,
};

use crate::Sheet;

/// The deepest `@media` condition evaluated; deeper ones never hold.
pub const MAX_MEDIA_DEPTH: u32 = 128;

/// The deepest `@container` condition evaluated.
const MAX_CONTAINER_DEPTH: u32 = 32;

/// Insets of an edge each, in pt.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

/// What `@media` conditions read: the viewport and the window's preferences and capabilities.
/// One value for the whole tree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Env {
    /// The viewport in pt (CSS px).
    pub width: f32,
    pub height: f32,
    /// What system UI covers of each edge: the small viewport (`svw`…) is the viewport without
    /// it.
    pub safe_area: Insets,
    /// What the docked keyboard covers (only `bottom` is read): the dynamic viewport (`dvh`…)
    /// is the small one without it.
    pub keyboard: Insets,
    /// What `rem` and `em` are in a condition, in pt: 16 pt times the user's text scale.
    pub root_font_size: f32,
    /// `prefers-color-scheme: dark`.
    pub dark: bool,
    /// `prefers-contrast`.
    pub contrast: Contrast,
    /// `prefers-reduced-motion: reduce`.
    pub reduced_motion: bool,
    /// `prefers-reduced-transparency: reduce`.
    pub reduced_transparency: bool,
    /// `pointer`: the primary pointer's accuracy.
    pub pointer: Pointer,
    /// `any-pointer`: [`Env::ANY_COARSE`] | [`Env::ANY_FINE`], 0 for none.
    pub any_pointer: u8,
    /// `hover`: whether the primary pointer hovers.
    pub hover: Hover,
    /// `any-hover`.
    pub any_hover: Hover,
    /// The `platform` feature (an extension): `ios`, `android`… (`Platform::from_name` reads the
    /// name).
    pub platform: Platform,
    /// `resolution`: the device's pixels per CSS pixel (`dppx`, the device pixel ratio). `NaN`
    /// when the host does not say: then no `resolution` condition holds.
    pub resolution: f32,
}

impl Env {
    /// A coarse pointer is there: a touch screen.
    pub const ANY_COARSE: u8 = 1;
    /// A fine pointer is there: a trackpad, a mouse, a stylus.
    pub const ANY_FINE: u8 = 2;

    /// A `width` × `height` pt phone viewport on iOS: no insets, 16 pt `rem`, light, no
    /// contrast or motion preference, a touch screen without hover, no `resolution` known.
    pub const fn new(width: f32, height: f32) -> Self {
        Env {
            width,
            height,
            safe_area: Insets {
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
                left: 0.0,
            },
            keyboard: Insets {
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
                left: 0.0,
            },
            root_font_size: 16.0,
            dark: false,
            contrast: Contrast::NoPreference,
            reduced_motion: false,
            reduced_transparency: false,
            pointer: Pointer::Coarse,
            any_pointer: Self::ANY_COARSE,
            hover: Hover::None,
            any_hover: Hover::None,
            platform: Platform::Ios,
            resolution: f32::NAN,
        }
    }

    fn rem(&self) -> f32 {
        if self.root_font_size.is_finite() && self.root_font_size > 0.0 {
            self.root_font_size
        } else {
            16.0
        }
    }

    /// A length of a condition in pt: viewport units of this viewport, `cq*` of the small
    /// viewport (no container in `@media`), `em` as `rem`.
    fn len(&self, l: Length) -> f32 {
        let s = self.safe_area;
        let w = (self.width - s.left - s.right).max(0.0);
        let large = (self.width.max(0.0), self.height.max(0.0));
        let small = (w, (self.height - s.top - s.bottom).max(0.0));
        let dynamic = (
            w,
            (self.height - s.top - s.bottom.max(self.keyboard.bottom)).max(0.0),
        );
        let pick = |(w, h): (f32, f32), axis: u8| match axis {
            0 => w,
            1 => h,
            2 => w.min(h),
            _ => w.max(h),
        };
        let (vp, axis) = match l.unit {
            LengthUnit::Px => return l.value,
            LengthUnit::Vw => (large, 0),
            LengthUnit::Vh => (large, 1),
            LengthUnit::Vmin => (large, 2),
            LengthUnit::Vmax => (large, 3),
            LengthUnit::Svw | LengthUnit::Cqw => (small, 0),
            LengthUnit::Svh | LengthUnit::Cqh => (small, 1),
            LengthUnit::Svmin | LengthUnit::Cqmin => (small, 2),
            LengthUnit::Svmax | LengthUnit::Cqmax => (small, 3),
            LengthUnit::Dvw => (dynamic, 0),
            LengthUnit::Dvh => (dynamic, 1),
            LengthUnit::Dvmin => (dynamic, 2),
            LengthUnit::Dvmax => (dynamic, 3),
            _ => return l.value * self.rem(),
        };
        l.value / 100.0 * pick(vp, axis)
    }
}

/// Whether a condition holds in the environment. An unknown feature evaluates to unknown
/// (CSS Media Queries 4 §3.2 Kleene 3-valued logic), so neither it nor its `not` holds; a
/// condition deeper than the limit never holds; a container's `style()` query is unknown here.
pub fn holds(q: &MediaQuery, env: &Env, depth: u32) -> bool {
    eval(q, env, depth) == Some(true)
}

/// 3-valued evaluation (`None` = unknown, Media Queries 4 §3.2).
fn eval(q: &MediaQuery, env: &Env, depth: u32) -> Option<bool> {
    if depth > MAX_MEDIA_DEPTH {
        return None;
    }
    match q {
        MediaQuery::All(qs) => {
            let mut result = Some(true);
            for q in qs {
                match eval(q, env, depth + 1) {
                    Some(false) => return Some(false),
                    None => result = None,
                    Some(true) => {}
                }
            }
            result
        }
        MediaQuery::Any(qs) => {
            let mut result = Some(false);
            for q in qs {
                match eval(q, env, depth + 1) {
                    Some(true) => return Some(true),
                    None => result = None,
                    Some(false) => {}
                }
            }
            result
        }
        MediaQuery::Not(q) => eval(q, env, depth + 1).map(|b| !b),
        // Every declaration decoded as known is supported.
        MediaQuery::Supports(decls) => {
            Some(decls.iter().all(|d| d.known().is_some_and(Style::is_known)))
        }
        MediaQuery::Style { .. } => None,
        MediaQuery::Feature(f) => {
            let f = f.known()?;
            let (w, h) = (env.width, env.height);
            match f {
                MediaFeature::ColorScheme(s) => Some(
                    s.is_known()
                        && *s
                            == if env.dark {
                                ColorScheme::Dark
                            } else {
                                ColorScheme::Light
                            },
                ),
                MediaFeature::Contrast(c) => Some(c.is_known() && *c == env.contrast),
                MediaFeature::ReducedMotion(r) => Some(*r == env.reduced_motion),
                MediaFeature::MinWidth(l) => Some(l.unit.is_known() && w >= env.len(*l)),
                MediaFeature::MaxWidth(l) => Some(l.unit.is_known() && w <= env.len(*l)),
                MediaFeature::Platform(p) => Some(p.is_known() && *p == env.platform),
                MediaFeature::MinHeight(l) => Some(l.unit.is_known() && h >= env.len(*l)),
                MediaFeature::MaxHeight(l) => Some(l.unit.is_known() && h <= env.len(*l)),
                MediaFeature::MinAspectRatio(r) => Some(aspect(w, h) >= *r),
                MediaFeature::MaxAspectRatio(r) => Some(aspect(w, h) <= *r),
                MediaFeature::Orientation(o) => {
                    let portrait = h >= w;
                    Some(match o {
                        Orientation::Portrait => portrait,
                        Orientation::Landscape => !portrait,
                        _ => false,
                    })
                }
                MediaFeature::Hover(x) => Some(x.is_known() && *x == env.hover),
                MediaFeature::AnyHover(x) => Some(x.is_known() && *x == env.any_hover),
                MediaFeature::Pointer(p) => Some(p.is_known() && *p == env.pointer),
                MediaFeature::AnyPointer(p) => Some(match p {
                    Pointer::None => env.any_pointer == 0,
                    Pointer::Coarse => env.any_pointer & Env::ANY_COARSE != 0,
                    Pointer::Fine => env.any_pointer & Env::ANY_FINE != 0,
                    _ => false,
                }),
                MediaFeature::ReducedTransparency(r) => Some(*r == env.reduced_transparency),
                // Not known (`NaN`): unknown in Kleene 3-valued logic, so `not` also stays unknown.
                MediaFeature::MinResolution(r) => {
                    (!env.resolution.is_nan()).then(|| env.resolution >= *r)
                }
                MediaFeature::MaxResolution(r) => {
                    (!env.resolution.is_nan()).then(|| env.resolution <= *r)
                }
            }
        }
    }
}

/// Width over height; a viewport of no height is infinitely wide.
fn aspect(width: f32, height: f32) -> f32 {
    if height > 0.0 {
        width / height
    } else {
        f32::INFINITY
    }
}

impl Sheet {
    /// Whether each `@media` condition of the stylesheet holds in the environment, by index. A
    /// node's bits are these, then its `@container` ones ([`Sheet::node_bits`]). When the
    /// environment changes, the nodes to restyle are those whose [`crate::NodeMatch::conds`]
    /// name a condition whose bit flipped.
    pub fn condition_bits(&self, env: &Env) -> Vec<bool> {
        self.stylesheet()
            .media
            .iter()
            .map(|q| holds(q, env, 1))
            .collect()
    }

    /// Whether `@container` condition `c` holds for a node: every query of it holds against
    /// the facts `facts(query)` gives of the query's container — `None` when the node has no
    /// such container, and the condition does not hold.
    ///
    /// Finding the container is the caller's: the nearest ancestor whose `container-name`
    /// has the query's `name` (when it has one) and whose `container-type` fits what the query
    /// reads ([`query_reads_size`]: `size` when it reads the height, `inline-size` or `size`
    /// when only the width). Those are computed styles and layout boxes, which this crate does
    /// not have.
    pub fn container_holds<'f>(
        &self,
        c: u16,
        mut facts: impl FnMut(&css_schema::ContainerQuery) -> Option<ContainerFacts<'f>>,
    ) -> bool {
        self.stylesheet()
            .containers
            .get(usize::from(c))
            .is_some_and(|cond| {
                cond.queries
                    .iter()
                    .all(|q| facts(q).is_some_and(|f| container_query_holds(&q.condition, &f)))
            })
    }
}

/// What a container query reads of its container: `(width, height)`.
pub fn query_reads_size(q: &MediaQuery) -> (bool, bool) {
    fn go(q: &MediaQuery, w: &mut bool, h: &mut bool, depth: u32) {
        if depth > MAX_CONTAINER_DEPTH {
            return;
        }
        match q {
            MediaQuery::All(qs) | MediaQuery::Any(qs) => {
                qs.iter().for_each(|q| go(q, w, h, depth + 1));
            }
            MediaQuery::Not(q) => go(q, w, h, depth + 1),
            MediaQuery::Feature(f) => match f.known() {
                Some(MediaFeature::MinWidth(_) | MediaFeature::MaxWidth(_)) => *w = true,
                Some(MediaFeature::MinHeight(_) | MediaFeature::MaxHeight(_)) => *h = true,
                Some(
                    MediaFeature::MinAspectRatio(_)
                    | MediaFeature::MaxAspectRatio(_)
                    | MediaFeature::Orientation(_),
                ) => {
                    *w = true;
                    *h = true;
                }
                _ => {}
            },
            _ => {}
        }
    }
    let (mut w, mut h) = (false, false);
    go(q, &mut w, &mut h, 0);
    (w, h)
}

/// Whether a container query has a `style()` query.
pub fn query_reads_style(q: &MediaQuery) -> bool {
    fn go(q: &MediaQuery, depth: u32) -> bool {
        depth <= MAX_CONTAINER_DEPTH
            && match q {
                MediaQuery::Style { .. } => true,
                MediaQuery::All(qs) | MediaQuery::Any(qs) => qs.iter().any(|q| go(q, depth + 1)),
                MediaQuery::Not(q) => go(q, depth + 1),
                _ => false,
            }
    }
    go(q, 0)
}

/// Whether a container query's lengths read the environment's viewport: a viewport unit, or a
/// container unit (the small viewport stands in where the container has no container). A
/// viewport change must evaluate such a condition again.
pub fn query_reads_viewport(q: &MediaQuery) -> bool {
    fn go(q: &MediaQuery, depth: u32) -> bool {
        if depth > MAX_CONTAINER_DEPTH {
            return false;
        }
        match q {
            MediaQuery::All(qs) | MediaQuery::Any(qs) => qs.iter().any(|q| go(q, depth + 1)),
            MediaQuery::Not(q) => go(q, depth + 1),
            MediaQuery::Feature(f) => match f.known() {
                Some(
                    MediaFeature::MinWidth(l)
                    | MediaFeature::MaxWidth(l)
                    | MediaFeature::MinHeight(l)
                    | MediaFeature::MaxHeight(l),
                ) => l.unit.is_viewport() || l.unit.is_container(),
                _ => false,
            },
            _ => false,
        }
    }
    go(q, 0)
}

/// `style(--name: value)` against a container's computed custom properties: see
/// [`ContainerFacts::style`].
pub type StyleQuery<'a> = &'a dyn Fn(&str, Option<&[Component]>) -> bool;

/// The facts a container query reads of its container.
#[derive(Clone, Copy)]
pub struct ContainerFacts<'a> {
    /// The content box in pt; `None` before the container's first layout (a size feature is
    /// then false, as CSS's unknown).
    pub size: Option<(f32, f32)>,
    /// The environment: `rem` and the viewport units of the condition.
    pub env: &'a Env,
    /// `em` in pt: the container's font size.
    pub font_size: f32,
    /// `cq*` of the condition: the content box width and height of the container's own nearest
    /// containers (CSS Contain 3 §6); `None` for an axis without one, where the small viewport
    /// stands in.
    pub container_units: (Option<f32>, Option<f32>),
    /// `style(--name: value)` (`value` `None`: `style(--name)`, it has a value): whether the
    /// container's computed custom property matches. The comparison is the caller's — the engine
    /// compares a registered property's computed values through `css_compiler::grammar::computed`,
    /// an unregistered one's tokens. `None`: every style query is false.
    pub style: Option<StyleQuery<'a>>,
}

impl ContainerFacts<'_> {
    /// A length of the condition in pt: relative units computed on the container.
    pub fn len(&self, l: Length) -> f32 {
        // Each axis of `cq*`: the container's own container's, else the small viewport's (as
        // `Env::len` reads a container unit).
        let axis = |own: Option<f32>, unit: LengthUnit| {
            own.unwrap_or_else(|| self.env.len(Length { value: 100.0, unit }))
        };
        let (w, h) = (
            || axis(self.container_units.0, LengthUnit::Cqw),
            || axis(self.container_units.1, LengthUnit::Cqh),
        );
        let size = match l.unit {
            LengthUnit::Em => return l.value * self.font_size,
            LengthUnit::Cqw => w(),
            LengthUnit::Cqh => h(),
            LengthUnit::Cqmin => w().min(h()),
            LengthUnit::Cqmax => w().max(h()),
            // `px`, `rem` and the viewport units.
            _ => return self.env.len(l),
        };
        l.value / 100.0 * size
    }
}

/// Whether a container query's condition holds for a container.
pub fn container_query_holds(q: &MediaQuery, f: &ContainerFacts<'_>) -> bool {
    fn go(q: &MediaQuery, f: &ContainerFacts<'_>, depth: u32) -> bool {
        if depth > MAX_CONTAINER_DEPTH {
            return false;
        }
        match q {
            MediaQuery::All(qs) => qs.iter().all(|q| go(q, f, depth + 1)),
            MediaQuery::Any(qs) => qs.iter().any(|q| go(q, f, depth + 1)),
            MediaQuery::Not(q) => !go(q, f, depth + 1),
            MediaQuery::Style { name, value } => f.style.is_some_and(|s| s(name, value.as_deref())),
            MediaQuery::Feature(feat) => {
                let (Some((w, h)), Some(feat)) = (f.size, feat.known()) else {
                    return false;
                };
                // Relative units are computed against the query container (CSS Contain 3 §6):
                // `em` its font size, `rem` and the viewport units of the environment, `cq*` of
                // the container's own containers.
                let len = |l: &Length| f.len(*l);
                let ratio = aspect(w, h);
                match feat {
                    MediaFeature::MinWidth(l) => w >= len(l),
                    MediaFeature::MaxWidth(l) => w <= len(l),
                    MediaFeature::MinHeight(l) => h >= len(l),
                    MediaFeature::MaxHeight(l) => h <= len(l),
                    MediaFeature::MinAspectRatio(r) => ratio >= *r,
                    MediaFeature::MaxAspectRatio(r) => ratio <= *r,
                    MediaFeature::Orientation(o) => match o {
                        Orientation::Portrait => h >= w,
                        Orientation::Landscape => h < w,
                        _ => false,
                    },
                    _ => false,
                }
            }
            MediaQuery::Supports(_) => false,
        }
    }
    go(q, f, 0)
}
