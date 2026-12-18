//! Full cascade resolution for one node: `css-vars`, `css-paint`, Yoga layout extraction,
//! pre-layout percentage-preserving visual properties (`border-*-radius`, `transform`,
//! `transform-origin`, `perspective`), `::placeholder`, `--glass-tint`, `ColorRole`, and `get_var`.

use std::cmp::Reverse;
use std::sync::Arc;

use css_match::Sheet;
use css_motion::Declared;
use css_paint::value::{ColorValue, Family, Filter, HostColor, StyleValue};
use css_paint::{Inherited, NodeKind, PaintEnv};
use css_schema::{
    self as schema, ColorExpr, ColorRole, ColorScheme, Component, Contrast, CssWide, CustomDecl,
    FontGeneric, FontVariantCaps, FontVariantNumeric, Num, Pseudo, Style as Decl, StylePart,
    StyleProp, TextStyle, TransformFn, TransformOp,
};
use css_values::{CalcExpr, Lens, MEDIUM, border_decls, env_mask, font_size, len, no_border};
use css_vars::{Group, PRESENTATIONAL, Vars, compute_with, resolve_with_dir, rollback, rollback_custom};

use crate::motion_interp::TransformChannels;
use crate::node::{ComponentKind, DEP_EM, DEP_ENV_MASK, DEP_SCHEME, DEP_VIEWPORT, DirAttr};
use crate::patch::*;

/// Default iOS HIG / Material-aligned system color role palette (`0xAARRGGBB`).
#[derive(Clone, Debug)]
pub struct ColorRoles {
    pub light: [u32; NUC_RN_COLOR_ROLE_COUNT],
    pub dark: [u32; NUC_RN_COLOR_ROLE_COUNT],
}

impl Default for ColorRoles {
    fn default() -> Self {
        Self {
            // Indices match css_schema::ColorRole 0..=25.
            light: [
                0xFF000000, // 0: Label
                0x993C3C43, // 1: SecondaryLabel
                0x4D3C3C43, // 2: TertiaryLabel
                0x2E3C3C43, // 3: QuaternaryLabel
                0x4D3C3C43, // 4: Placeholder
                0xFF007AFF, // 5: Link
                0xFF007AFF, // 6: Accent
                0x4A3C3C43, // 7: Separator
                0xFFFFFFFF, // 8: Background
                0xFFF2F2F7, // 9: SecondaryBackground
                0xFFFFFFFF, // 10: TertiaryBackground
                0xFFF2F2F7, // 11: GroupedBackground
                0xFFFFFFFF, // 12: SecondaryGroupedBackground
                0x33787880, // 13: Fill
                0x29787880, // 14: SecondaryFill
                0xFFFF3B30, // 15: SystemRed
                0xFFFF9500, // 16: SystemOrange
                0xFFFFCC00, // 17: SystemYellow
                0xFF34C759, // 18: SystemGreen
                0xFF30B0C7, // 19: SystemTeal
                0xFF007AFF, // 20: SystemBlue
                0xFF5856D6, // 21: SystemIndigo
                0xFFAF52DE, // 22: SystemPurple
                0xFFFF2D55, // 23: SystemPink
                0xFF8E8E93, // 24: SystemGray
                0xFFFFFFFF, // 25: OnAccent
            ],
            dark: [
                0xFFFFFFFF, // 0: Label
                0x99EBEBF5, // 1: SecondaryLabel
                0x4DEBEBF5, // 2: TertiaryLabel
                0x2EEBEBF5, // 3: QuaternaryLabel
                0x4DEBEBF5, // 4: Placeholder
                0xFF0A84FF, // 5: Link
                0xFF0A84FF, // 6: Accent
                0x99545458, // 7: Separator
                0xFF000000, // 8: Background
                0xFF1C1C1E, // 9: SecondaryBackground
                0xFF2C2C2E, // 10: TertiaryBackground
                0xFF000000, // 11: GroupedBackground
                0xFF1C1C1E, // 12: SecondaryGroupedBackground
                0x5C787880, // 13: Fill
                0x52787880, // 14: SecondaryFill
                0xFFFF453A, // 15: SystemRed
                0xFFFF9F0A, // 16: SystemOrange
                0xFFFFD60A, // 17: SystemYellow
                0xFF30D158, // 18: SystemGreen
                0xFF40C8E0, // 19: SystemTeal
                0xFF0A84FF, // 20: SystemBlue
                0xFF5E5CE6, // 21: SystemIndigo
                0xFFBF5AF2, // 22: SystemPurple
                0xFFFF375F, // 23: SystemPink
                0xFF8E8E93, // 24: SystemGray
                0xFFFFFFFF, // 25: OnAccent
            ],
        }
    }
}

impl ColorRoles {
    #[inline]
    pub fn get(&self, role: ColorRole, dark: bool) -> u32 {
        let table = if dark { &self.dark } else { &self.light };
        let idx = usize::from(role.code());
        table.get(idx).copied().unwrap_or(table[0])
    }

    pub fn resolve_style_color(
        &self,
        val: &StyleValue,
        dark: bool,
        high_contrast: bool,
    ) -> Option<u32> {
        match val {
            StyleValue::Rgba { r, g, b, a } => Some(pack_argb(*a, *r, *g, *b)),
            StyleValue::ColorRole(role) => Some(self.get(*role, dark)),
            StyleValue::P3(_) => css_paint::srgb8_of(val).map(pack_srgb8),
            StyleValue::ColorSet(set) => {
                let scheme = if dark {
                    ColorScheme::Dark
                } else {
                    ColorScheme::Light
                };
                let contrast = if high_contrast {
                    Contrast::More
                } else {
                    Contrast::NoPreference
                };
                self.resolve_host_color(&set.get(scheme, contrast), dark, 0)
            }
            StyleValue::Mix(m) => self.resolve_host_color(&HostColor::Mix(m.clone()), dark, 0),
            StyleValue::From(f) => self.resolve_host_color(&HostColor::From(f.clone()), dark, 0),
            _ => None,
        }
    }

    pub fn resolve_color_value(
        &self,
        cv: &ColorValue,
        dark: bool,
        high_contrast: bool,
    ) -> Option<u32> {
        match cv {
            ColorValue::Color(hc) => self.resolve_host_color(hc, dark, 0),
            ColorValue::Set(set) => {
                let scheme = if dark {
                    ColorScheme::Dark
                } else {
                    ColorScheme::Light
                };
                let contrast = if high_contrast {
                    Contrast::More
                } else {
                    Contrast::NoPreference
                };
                self.resolve_host_color(&set.get(scheme, contrast), dark, 0)
            }
        }
    }

    pub fn resolve_host_color(&self, hc: &HostColor, dark: bool, depth: usize) -> Option<u32> {
        if depth > css_paint::value::MAX_COLOR_DEPTH {
            return None;
        }
        match hc {
            HostColor::Rgba { r, g, b, a } => Some(pack_argb(*a, *r, *g, *b)),
            HostColor::Role(role) => Some(self.get(*role, dark)),
            HostColor::P3(v) => css_paint::srgb8_of(&StyleValue::P3(*v)).map(pack_srgb8),
            HostColor::Mix(mix) => {
                let ca = self.resolve_host_color(&mix.a, dark, depth + 1)?;
                let cb = self.resolve_host_color(&mix.b, dark, depth + 1)?;
                let pa = (1.0 - mix.share) * mix.alpha * 100.0;
                let pb = mix.share * mix.alpha * 100.0;
                let expr = schema::Color::Expr(Box::new(ColorExpr::Mix {
                    space: mix.space,
                    hue: mix.hue,
                    a: unpack_argb_to_schema(ca),
                    pa: Some(Num(pa)),
                    b: unpack_argb_to_schema(cb),
                    pb: Some(Num(pb)),
                }));
                let resolved = css_paint::color_value(&expr, &css_paint::ROOT_COLOR);
                css_paint::srgb8_of(&resolved).map(pack_srgb8)
            }
            HostColor::From(from) => {
                let orig = self.resolve_host_color(&from.origin, dark, depth + 1)?;
                let expr = schema::Color::Expr(Box::new(ColorExpr::From {
                    model: from.model,
                    origin: unpack_argb_to_schema(orig),
                    channels: from.channels.clone(),
                }));
                let resolved = css_paint::color_value(&expr, &css_paint::ROOT_COLOR);
                css_paint::srgb8_of(&resolved).map(pack_srgb8)
            }
        }
    }
}

#[inline]
pub const fn pack_argb(a: u8, r: u8, g: u8, b: u8) -> u32 {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

#[inline]
const fn pack_srgb8(c: [u8; 4]) -> u32 {
    pack_argb(c[3], c[0], c[1], c[2])
}

#[inline]
const fn unpack_argb_to_schema(argb: u32) -> schema::Color {
    schema::Color::Rgba {
        a: ((argb >> 24) & 0xFF) as u8,
        r: ((argb >> 16) & 0xFF) as u8,
        g: ((argb >> 8) & 0xFF) as u8,
        b: (argb & 0xFF) as u8,
    }
}

/// Standard iOS Dynamic Type sizes scaled by `font_scale`.
pub fn text_style_size(style: TextStyle, font_scale: f32) -> f32 {
    let base = match style {
        TextStyle::LargeTitle => 34.0,
        TextStyle::Title => 28.0,
        TextStyle::Title2 => 22.0,
        TextStyle::Title3 => 20.0,
        TextStyle::Headline => 17.0,
        TextStyle::Subheadline => 15.0,
        TextStyle::Body => 17.0,
        TextStyle::Callout => 16.0,
        TextStyle::Footnote => 13.0,
        TextStyle::Caption => 12.0,
        TextStyle::Caption2 => 11.0,
        _ => 17.0,
    };
    base * if font_scale.is_finite() && font_scale > 0.0 { font_scale } else { 1.0 }
}

/// Optional motion metadata produced during cascade resolution when the stylesheet declares motion.
#[derive(Clone, Debug)]
pub struct ResolvedMotionData {
    pub declared: Option<Arc<Declared>>,
    pub has_starting: bool,
    pub channels: TransformChannels,
    /// Node declarations kept only when `declared` has `@keyframes` animations.
    pub decls: Box<[Decl]>,
    pub used_dark: bool,
    pub rtl: bool,
}

/// Extra resolution output produced under `--features full` for `CssView` nodes and direct
/// foreign children of a `CssView` (Taffy island participants).
#[cfg(feature = "full")]
#[derive(Clone)]
pub struct FullResolution {
    pub decls: Box<[Decl]>,
    pub visual_props: Vec<(StyleProp, StyleValue)>,
    pub box_needs: css_paint::BoxNeeds,
    pub node_lens: Lens,
    pub rtl: bool,
    pub used_dark: bool,
    pub container_type: schema::ContainerType,
    pub container_names: Vec<String>,
    pub reads_container_units: bool,
    pub declared_motion: Option<Arc<Declared>>,
    pub has_starting: bool,
    pub important_layout_mask: u64,
    pub important_visual_mask: u64,
}

/// Output of resolving one node through the full CSS cascade.
pub struct NodeResolution {
    pub vars: Vars,
    pub inherited: Inherited,
    pub em: f32,
    pub env_deps: u16,
    pub resolved: ResolvedStyle,
    pub motion: Option<ResolvedMotionData>,
    #[cfg(feature = "full")]
    pub full: Option<FullResolution>,
}

/// Inputs for resolving one node.
pub struct ResolveCtx<'a> {
    pub sheet: Option<&'a Sheet>,
    pub applying_rules: &'a [u32],
    pub surface_id: i32,
    pub tag: i32,
    pub kind: ComponentKind,
    pub dir_attr: DirAttr,
    pub inline_vars: &'a [CustomDecl],
    pub watched_states: u32,
    pub parent_vars: Option<&'a Vars>,
    pub parent_inherited: &'a Inherited,
    pub parent_em: f32,
    pub base_lens: &'a Lens,
    pub font_scale: f32,
    pub prefers_dark: bool,
    pub high_contrast: bool,
    pub color_roles: &'a ColorRoles,
    pub is_root: bool,
    pub sheet_has_motion: bool,
    pub include_starting: bool,
    pub track_motion_channels: bool,
    #[cfg(feature = "full")]
    pub container_units: (Option<f32>, Option<f32>),
    #[cfg(feature = "full")]
    pub parent_container: (schema::ContainerType, &'a [String]),
    #[cfg(feature = "full")]
    pub want_full: bool,
}

fn rule_part(rule: &schema::StyleRule) -> Option<StylePart> {
    rule.selector.subject.pseudo.iter().find_map(|p| match p.known() {
        Some(Pseudo::Part(part)) => Some(*part),
        _ => None,
    })
}

fn group_of(layer: Option<u16>) -> Group {
    // 0 = USER_AGENT, 1 = PRESENTATIONAL, 2+ = author layers (unlayered highest).
    2 + layer.map_or(u64::from(u32::MAX), u64::from)
}

/// Check host support after substitution and before replacing each earlier
/// longhand. An unsupported shorthand component need not invalidate its peers.
pub(crate) fn resolve_fabric<'a>(
    decls: &'a [Decl], vars: &Vars, dark: bool, rtl: bool,
) -> css_vars::Resolved<'a> {
    use schema::background::Image;
    let mut resolved = css_vars::resolve_with_dir_filtered(decls, vars, dark, rtl, |prop, value, styles| {
        for st in styles {
            match st {
                Decl::Shadows(StyleProp::TextShadow, list) if list.len() > 1 => return false,
                Decl::InterpolateSize(true) => return false,
                Decl::TextDecorationStyle(schema::TextDecorationStyle::Wavy)
                    if prop == StyleProp::TextDecorationStyle => return false,
                Decl::TextDecorationLine(bits) if prop == StyleProp::TextDecorationLine
                    && bits & schema::TextDecorationLine::OVERLINE != 0 => return false,
                Decl::BackgroundImage(layers) | Decl::MaskImage(layers)
                    if layers.iter().any(|l| matches!(l, Image::Url(_) | Image::Set(_))) =>
                {
                    return prop == StyleProp::BackgroundColor && css_vars::has_background_color(value);
                }
                // Lite compiles only the color slot of a pending background.
                // The substituted grammar result still includes every layer.
                #[cfg(not(feature = "full"))]
                _ if prop == StyleProp::BackgroundColor && st.prop() != prop
                    && !css_vars::is_default_bg_layer_style(st) =>
                {
                    return css_vars::has_background_color(value);
                }
                _ => {}
            }
        }
        true
    });
    // Invalid at computed-value time means unset. Like an authored unset
    // on this non-inherited property it requests auto, including when the
    // declaration is important. Absence of the property stays unstyled.
    if resolved.invalid.contains(&StyleProp::UserSelect) {
        resolved.decls.to_mut().push(Decl::UserSelect(schema::UserSelect::Auto));
    }
    resolved
}

/// Resolves a single node's variables, inherited state, and `ResolvedStyle`.
pub fn resolve_node(ctx: &ResolveCtx<'_>) -> NodeResolution {
    let mut normal_rules: Vec<u32> = Vec::new();
    let mut important_rules: Vec<u32> = Vec::new();
    let mut placeholder_normal: Vec<u32> = Vec::new();
    let mut placeholder_important: Vec<u32> = Vec::new();
    let mut has_starting = false;

    if let Some(sheet) = ctx.sheet {
        let rules = &sheet.stylesheet().rules;
        for &ri in ctx.applying_rules {
            let Some(r) = rules.get(ri as usize) else {
                continue;
            };
            if r.exit {
                continue;
            }
            if r.starting {
                has_starting = true;
                if !ctx.include_starting {
                    continue;
                }
            }
            match rule_part(r) {
                None => {
                    if r.important {
                        important_rules.push(ri);
                    } else {
                        normal_rules.push(ri);
                    }
                }
                Some(StylePart::Placeholder) if ctx.kind == ComponentKind::TextInput => {
                    if r.important {
                        placeholder_important.push(ri);
                    } else {
                        placeholder_normal.push(ri);
                    }
                }
                Some(_) => {}
            }
        }
        // CSS Cascade 5: !important reverses layer order (earlier layers beat later layers;
        // layered !important beats unlayered !important).
        if important_rules.len() > 1 {
            important_rules.sort_by_key(|&i| {
                let (layer, spec, idx) = sheet.cascade_key(i);
                (Reverse(layer), spec, idx)
            });
        }
        if placeholder_important.len() > 1 {
            placeholder_important.sort_by_key(|&i| {
                let (layer, spec, idx) = sheet.cascade_key(i);
                (Reverse(layer), spec, idx)
            });
        }
    }

    // 1. Collect declarations and custom properties in cascade order.
    let mut raw_decls: Vec<Decl> = Vec::new();
    let mut raw_groups: Vec<Group> = Vec::new();
    let mut raw_customs: Vec<&CustomDecl> = Vec::new();
    let mut raw_custom_groups: Vec<Group> = Vec::new();

    // HTML `dir` attribute acts as a presentational hint for CSS `direction`.
    match ctx.dir_attr {
        DirAttr::Rtl => {
            raw_decls.push(Decl::Direction(schema::Direction::Rtl));
            raw_groups.push(PRESENTATIONAL);
        }
        DirAttr::Ltr => {
            raw_decls.push(Decl::Direction(schema::Direction::Ltr));
            raw_groups.push(PRESENTATIONAL);
        }
        DirAttr::Inherit => {}
    }

    if let Some(sheet) = ctx.sheet {
        let rules = &sheet.stylesheet().rules;
        for &ri in normal_rules.iter().chain(important_rules.iter()) {
            let r = &rules[ri as usize];
            let g = group_of(r.layer);
            for d in &r.decls {
                if let Some(known) = d.known()
                    && known.is_known()
                {
                    raw_decls.push(known.clone());
                    raw_groups.push(g);
                }
            }
            for c in &r.custom {
                raw_customs.push(c);
                raw_custom_groups.push(g);
            }
        }
    }

    // Inline `--*` custom properties win over stylesheet rules (unlayered author inline).
    let inline_group = group_of(None);
    for c in ctx.inline_vars {
        raw_customs.push(c);
        raw_custom_groups.push(inline_group);
    }

    #[allow(unused_mut)]
    let mut parent_lens = Lens {
        em: ctx.parent_em,
        ..*ctx.base_lens
    };
    #[cfg(feature = "full")]
    {
        parent_lens.viewport.container = ctx.container_units;
    }

    // 2. Determine used color scheme for `light-dark()` in vars & declarations.
    let initial_used_dark = css_paint::used_dark(&raw_decls, ctx.parent_inherited, ctx.prefers_dark);

    // 3. Compute CSS custom properties (`css-vars`).
    let registered = ctx
        .sheet
        .map_or(&[][..], |s| s.stylesheet().properties.as_slice());
    let custom_rolled = rollback_custom(&raw_customs, &raw_custom_groups);
    let len_fn = |l: schema::Length| len(l, &parent_lens);
    let mut vars = compute_with(
        ctx.parent_vars,
        &custom_rolled,
        registered,
        initial_used_dark,
        Some(&len_fn),
    );

    // 4. Determine computed `direction` (`rtl`) before resolving logical properties `197..=216`.
    let rtl = compute_direction_rtl(
        &raw_decls,
        &raw_groups,
        &vars,
        initial_used_dark,
        ctx.parent_inherited.direction() == schema::Direction::Rtl,
    );

    // 5. Convert flow-relative logical longhands to physical Left/Right, rollback, and resolve `var()`.
    let has_logical = raw_decls.iter().any(|d| d.prop().is_logical());
    if has_logical {
        for d in &mut raw_decls {
            if d.prop().is_logical() {
                let moved = std::mem::replace(d, Decl::Order(0));
                *d = moved.resolve_logical(rtl);
            }
        }
    }
    let rolled = rollback(&raw_decls, &raw_groups);
    let mut resolved_vars = resolve_fabric(&rolled, &vars, initial_used_dark, rtl);

    // Re-check `used_dark` if `color-scheme` came from a `var()`; re-resolve if it changed.
    let used_dark =
        css_paint::used_dark(&resolved_vars.decls, ctx.parent_inherited, ctx.prefers_dark);
    if used_dark != initial_used_dark {
        vars = compute_with(
            ctx.parent_vars,
            &custom_rolled,
            registered,
            used_dark,
            Some(&len_fn),
        );
        resolved_vars = resolve_fabric(&rolled, &vars, used_dark, rtl);
    }
    let decls: &[Decl] = &resolved_vars.decls;

    // 6. Compute node's own `em` (`font-size`) and `Lens`.
    let role_size = |ts: TextStyle| Some(text_style_size(ts, ctx.font_scale));
    let own_em = font_size(decls, &parent_lens, &role_size).unwrap_or(ctx.parent_em);
    #[allow(unused_mut)]
    let mut node_lens = Lens {
        em: own_em,
        ..*ctx.base_lens
    };
    #[cfg(feature = "full")]
    {
        node_lens.viewport.container = ctx.container_units;
    }

    // 7. Track environment dependencies (`env()`, viewport, `em`, `light-dark()` / roles).
    let mut env_deps = env_mask(decls) & DEP_ENV_MASK;
    if css_values::uses_viewport(decls) {
        env_deps |= DEP_VIEWPORT;
    }
    if css_values::uses_em(decls) {
        env_deps |= DEP_EM;
    }
    if resolved_vars.reads_scheme || decls_read_color_role(decls) {
        env_deps |= DEP_SCHEME;
    }
    if !registered.is_empty() && !custom_rolled.is_empty() {
        env_deps |= DEP_VIEWPORT | DEP_ENV_MASK | DEP_SCHEME;
    }

    // 8. Compute visual + inherited properties via `css-paint` (no Taffy).
    let paint_kind = to_paint_kind(ctx.kind);
    let paint_env = PaintEnv { lens: node_lens };
    let (visual_props, inherited) =
        css_paint::compute(paint_kind, decls, ctx.parent_inherited, &paint_env);

    // Track scheme/color-role dependencies produced by `css_paint::compute` (including
    // inherited `color: var(--label)`, `currentcolor`, `Shadows`, and `Filters::DropShadow`).
    if visual_props.iter().any(|(_, v)| style_value_reads_scheme(v))
        || (ctx.kind.inherits_color_target() && style_value_reads_scheme(inherited.color()))
    {
        env_deps |= DEP_SCHEME;
    }

    // For virtual `:root`, we only propagate `vars`, `inherited`, `em`, `env_deps` — no host patch.
    if ctx.is_root {
        return NodeResolution {
            vars,
            inherited,
            em: own_em,
            env_deps,
            resolved: ResolvedStyle::default(),
            motion: None,
            #[cfg(feature = "full")]
            full: None,
        };
    }

    // Extract motion declarations only when the stylesheet declares motion (zero overhead otherwise).
    let declared = if ctx.sheet_has_motion && !ctx.include_starting {
        Declared::of(decls).map(Arc::new)
    } else {
        None
    };
    let want_channels = ctx.sheet_has_motion
        && (declared.is_some() || ctx.track_motion_channels || ctx.include_starting || has_starting);
    let mut channels = TransformChannels::default();

    // 9. Populate `NucRnStylePatch` across Layout, Visual, and Text domains.
    let mut patch = NucRnStylePatch {
        surface_id: ctx.surface_id,
        tag: ctx.tag,
        watched_states: ctx.watched_states,
        ..NucRnStylePatch::default()
    };
    if (ctx.watched_states
        & (NUC_RN_STATE_ACTIVE | NUC_RN_STATE_FOCUS | NUC_RN_STATE_HOVER))
        != 0
    {
        patch.flags |= NUC_RN_PATCH_FLAG_NEEDS_NON_COLLAPSABLE;
    }
    if declared.is_some() {
        patch.flags |= NUC_RN_PATCH_FLAG_HAS_MOTION | NUC_RN_PATCH_FLAG_NEEDS_NON_COLLAPSABLE;
    }

    let mut extras = ResolvedExtras::default();

    // 9a. Layout domain (40 bits, from `decls`).
    extract_layout(decls, &node_lens, &inherited, ctx.parent_inherited, &mut patch);

    // 9b. Visual domain (25 bits, from `visual_props` + pre-layout `decls` for radii/transforms/origin/perspective).
    extract_visual(
        decls,
        &visual_props,
        &node_lens,
        &inherited,
        ctx.parent_inherited,
        &vars,
        ctx.kind,
        used_dark,
        ctx.high_contrast,
        ctx.color_roles,
        &mut env_deps,
        &mut patch,
        &mut extras,
        if want_channels { Some(&mut channels) } else { None },
    );

    // 9c. Text / Inherited domain (19 bits).
    extract_text(
        decls,
        &visual_props,
        &inherited,
        own_em,
        rtl,
        ctx.kind,
        ctx.font_scale,
        used_dark,
        ctx.high_contrast,
        ctx.color_roles,
        &mut patch,
        &mut extras,
    );

    // 9d. `::placeholder` color for `TextInput`.
    if ctx.kind == ComponentKind::TextInput
        && (!placeholder_normal.is_empty() || !placeholder_important.is_empty())
        && let Some(sheet) = ctx.sheet
    {
        let rules = &sheet.stylesheet().rules;
        let mut ph_decls = Vec::new();
        let mut ph_groups = Vec::new();
        for &ri in placeholder_normal.iter().chain(placeholder_important.iter()) {
            let r = &rules[ri as usize];
            let g = group_of(r.layer);
            for d in &r.decls {
                if let Some(known) = d.known()
                    && known.is_known()
                {
                    ph_decls.push(known.clone());
                    ph_groups.push(g);
                }
            }
        }
        let ph_rolled = rollback(&ph_decls, &ph_groups);
        let ph_resolved = resolve_with_dir(&ph_rolled, &vars, used_dark, rtl);
        if ph_resolved.reads_scheme {
            env_deps |= DEP_SCHEME;
        }
        let current_col = if *inherited.color() == StyleValue::Null {
            &css_paint::ROOT_COLOR
        } else {
            inherited.color()
        };
        let mut ph_color: Option<u32> = None;
        let mut ph_reads_scheme = false;
        for d in ph_resolved.decls.iter() {
            match d {
                Decl::Color(c) => {
                    let sv = css_paint::color_value(c, current_col);
                    ph_reads_scheme = style_value_reads_scheme(&sv);
                    ph_color =
                        ctx.color_roles
                            .resolve_style_color(&sv, used_dark, ctx.high_contrast);
                }
                Decl::Wide(StyleProp::Color, _) => {
                    ph_color = None;
                    ph_reads_scheme = false;
                }
                _ => {}
            }
        }
        if ph_reads_scheme {
            env_deps |= DEP_SCHEME;
        }
        if let Some(argb) = ph_color {
            patch.placeholder_color = argb;
            patch.present_text_mask |= NUC_RN_TEXT_PLACEHOLDER_COLOR;
        }
    }

    // 9e. Additive `!important` property masks (0 work when no `!important` rules match).
    #[cfg(feature = "full")]
    let (mut raw_imp_l, mut raw_imp_v) = (0u64, 0u64);
    if (!important_rules.is_empty() || !placeholder_important.is_empty())
        && let Some(sheet) = ctx.sheet
    {
        let (imp_l, imp_v, imp_t, _full_imp_l, _full_imp_v) = compute_important_masks(
            sheet,
            &important_rules,
            &placeholder_important,
            ctx.kind,
            &vars,
            used_dark,
            rtl,
            &mut patch,
        );
        #[cfg(feature = "full")]
        {
            raw_imp_l = _full_imp_l;
            raw_imp_v = _full_imp_v;
        }
        if (imp_l | imp_v | imp_t) != 0 {
            extras.important_layout_mask = imp_l;
            extras.important_visual_mask = imp_v;
            extras.important_text_mask = imp_t;
            patch.flags |= NUC_RN_PATCH_FLAG_HAS_IMPORTANT;
        }
    }

    let has_extras = extras.font_family.is_some()
        || !extras.transforms.is_empty()
        || !extras.box_shadows.is_empty()
        || !extras.filters.is_empty()
        || (extras.important_layout_mask
            | extras.important_visual_mask
            | extras.important_text_mask)
            != 0;

    #[cfg(feature = "full")]
    let full = if ctx.want_full {
        let (container_type, container_names) =
            extract_container_props(decls, ctx.parent_container.0, ctx.parent_container.1);
        // Pure declaration inspection over var()-substituted `decls` (zero thread-local state).
        let reads_container_units = css_values::uses_container(decls);
        if reads_container_units {
            env_deps |= crate::node::DEP_CONTAINER;
        }
        let box_needs = if ctx.kind == ComponentKind::CssView {
            css_paint::box_needs(decls)
        } else {
            css_paint::BoxNeeds::Nothing
        };
        let keep_visual_props = if ctx.kind == ComponentKind::CssView {
            visual_props
        } else {
            Vec::new()
        };
        Some(FullResolution {
            decls: decls.to_vec().into_boxed_slice(),
            visual_props: keep_visual_props,
            box_needs,
            node_lens,
            rtl,
            used_dark,
            container_type,
            container_names,
            reads_container_units,
            declared_motion: declared.clone(),
            has_starting,
            important_layout_mask: raw_imp_l,
            important_visual_mask: raw_imp_v,
        })
    } else {
        if css_values::uses_container(decls) {
            env_deps |= crate::node::DEP_CONTAINER;
        }
        None
    };

    let motion = if ctx.sheet_has_motion
        && (declared.is_some() || has_starting || ctx.track_motion_channels || ctx.include_starting)
    {
        let keep_decls = declared
            .as_ref()
            .is_some_and(|d| !d.animations.is_empty());
        Some(ResolvedMotionData {
            declared,
            has_starting,
            channels,
            decls: if keep_decls {
                decls.to_vec().into_boxed_slice()
            } else {
                Box::new([])
            },
            used_dark,
            rtl,
        })
    } else {
        None
    };

    NodeResolution {
        vars,
        inherited,
        em: own_em,
        env_deps,
        resolved: ResolvedStyle {
            patch,
            extras: if has_extras {
                Some(Box::new(extras))
            } else {
                None
            },
        },
        motion,
        #[cfg(feature = "full")]
        full,
    }
}

/// Resolves a single `@keyframes` block overlaid on a node's resolved declarations.
#[allow(clippy::too_many_arguments)]
pub fn resolve_keyframe_decls(
    node_decls: &[Decl],
    frame_decls: &[Decl],
    vars: &Vars,
    parent_inherited: &Inherited,
    parent_em: f32,
    base_lens: &Lens,
    kind: ComponentKind,
    font_scale: f32,
    used_dark: bool,
    high_contrast: bool,
    rtl: bool,
    color_roles: &ColorRoles,
) -> (ResolvedStyle, TransformChannels) {
    let mut combined = Vec::with_capacity(node_decls.len() + frame_decls.len());
    combined.extend_from_slice(node_decls);
    combined.extend_from_slice(frame_decls);

    let parent_lens = Lens {
        em: parent_em,
        ..*base_lens
    };
    let role_size = |ts: TextStyle| Some(text_style_size(ts, font_scale));
    let own_em = font_size(&combined, &parent_lens, &role_size).unwrap_or(parent_em);
    let node_lens = Lens {
        em: own_em,
        ..*base_lens
    };

    let paint_kind = to_paint_kind(kind);
    let paint_env = PaintEnv { lens: node_lens };
    let (visual_props, inherited) =
        css_paint::compute(paint_kind, &combined, parent_inherited, &paint_env);

    let mut patch = NucRnStylePatch::default();
    let mut extras = ResolvedExtras::default();
    let mut env_deps = 0u16;
    let mut channels = TransformChannels::default();

    extract_layout(&combined, &node_lens, &inherited, parent_inherited, &mut patch);
    extract_visual(
        &combined,
        &visual_props,
        &node_lens,
        &inherited,
        parent_inherited,
        vars,
        kind,
        used_dark,
        high_contrast,
        color_roles,
        &mut env_deps,
        &mut patch,
        &mut extras,
        Some(&mut channels),
    );
    extract_text(
        &combined,
        &visual_props,
        &inherited,
        own_em,
        rtl,
        kind,
        font_scale,
        used_dark,
        high_contrast,
        color_roles,
        &mut patch,
        &mut extras,
    );

    let has_extras = extras.font_family.is_some()
        || !extras.transforms.is_empty()
        || !extras.box_shadows.is_empty()
        || !extras.filters.is_empty();

    (
        ResolvedStyle {
            patch,
            extras: if has_extras {
                Some(Box::new(extras))
            } else {
                None
            },
        },
        channels,
    )
}

fn to_paint_kind(kind: ComponentKind) -> NodeKind {
    match kind {
        ComponentKind::View
        | ComponentKind::CssView
        | ComponentKind::LiquidGlass
        | ComponentKind::Switch
        | ComponentKind::Pressable
        | ComponentKind::Svg
        | ComponentKind::Symbol
        | ComponentKind::ActivityIndicator => NodeKind::Box,
        ComponentKind::ScrollView => NodeKind::Scroll,
        ComponentKind::Text => NodeKind::Text,
        ComponentKind::TextInput => NodeKind::TextField,
        ComponentKind::Image => NodeKind::Image,
        ComponentKind::TextSpan => NodeKind::Run,
    }
}

#[cfg(feature = "full")]
fn extract_container_props(
    decls: &[Decl],
    parent_type: schema::ContainerType,
    parent_names: &[String],
) -> (schema::ContainerType, Vec<String>) {
    let mut kind = schema::ContainerType::Normal;
    let mut names: Vec<String> = Vec::new();
    for d in decls {
        match d {
            Decl::ContainerType(t) => kind = *t,
            Decl::ContainerName(v) => names.clone_from(v),
            Decl::Wide(StyleProp::ContainerType, CssWide::Inherit) => kind = parent_type,
            Decl::Wide(StyleProp::ContainerType, CssWide::Initial | CssWide::Unset) => {
                kind = schema::ContainerType::Normal;
            }
            Decl::Wide(StyleProp::ContainerName, CssWide::Inherit) => {
                names.clear();
                names.extend_from_slice(parent_names);
            }
            Decl::Wide(StyleProp::ContainerName, CssWide::Initial | CssWide::Unset) => {
                names.clear();
            }
            _ => {}
        }
    }
    (kind, names)
}

fn compute_direction_rtl(
    raw_decls: &[Decl],
    raw_groups: &[Group],
    vars: &Vars,
    dark: bool,
    parent_rtl: bool,
) -> bool {
    let mut dir_decls = Vec::new();
    let mut dir_groups = Vec::new();
    for (d, &g) in raw_decls.iter().zip(raw_groups.iter()) {
        if d.prop() == StyleProp::Direction {
            dir_decls.push(d.clone());
            dir_groups.push(g);
        }
    }
    if dir_decls.is_empty() {
        return parent_rtl;
    }
    let rolled = rollback(&dir_decls, &dir_groups);
    let resolved = resolve_with_dir(&rolled, vars, dark, parent_rtl);
    let mut rtl = parent_rtl;
    for d in resolved.decls.iter() {
        match d {
            Decl::Direction(schema::Direction::Rtl) => rtl = true,
            Decl::Direction(schema::Direction::Ltr) => rtl = false,
            Decl::Wide(StyleProp::Direction, CssWide::Initial) => rtl = false,
            Decl::Wide(StyleProp::Direction, CssWide::Inherit | CssWide::Unset) => rtl = parent_rtl,
            _ => {}
        }
    }
    rtl
}

fn host_color_reads_scheme(hc: &HostColor, depth: usize) -> bool {
    if depth > css_paint::value::MAX_COLOR_DEPTH {
        return false;
    }
    match hc {
        HostColor::Role(_) => true,
        HostColor::Mix(m) => {
            host_color_reads_scheme(&m.a, depth + 1) || host_color_reads_scheme(&m.b, depth + 1)
        }
        HostColor::From(f) => host_color_reads_scheme(&f.origin, depth + 1),
        HostColor::Rgba { .. } | HostColor::P3(_) => false,
    }
}

fn color_value_reads_scheme(cv: &ColorValue) -> bool {
    match cv {
        ColorValue::Color(hc) => host_color_reads_scheme(hc, 0),
        ColorValue::Set(_) => true,
    }
}

fn style_value_reads_scheme(val: &StyleValue) -> bool {
    match val {
        StyleValue::ColorRole(_) | StyleValue::ColorSet(_) => true,
        StyleValue::Mix(m) => {
            host_color_reads_scheme(&m.a, 0) || host_color_reads_scheme(&m.b, 0)
        }
        StyleValue::From(f) => host_color_reads_scheme(&f.origin, 0),
        StyleValue::Shadows(list) => list.iter().any(|s| color_value_reads_scheme(&s.color)),
        StyleValue::Filters(list) => list.iter().any(|f| match f {
            Filter::DropShadow { color, .. } => color_value_reads_scheme(color),
            _ => false,
        }),
        _ => false,
    }
}

fn decls_read_color_role(decls: &[Decl]) -> bool {
    fn color_has_role(c: &schema::Color) -> bool {
        match c {
            schema::Color::Role(_) => true,
            schema::Color::Expr(e) => match e.as_ref() {
                ColorExpr::Mix { a, b, .. } => color_has_role(a) || color_has_role(b),
                ColorExpr::From { origin, .. } => color_has_role(origin),
            },
            _ => false,
        }
    }
    decls.iter().any(|d| match d {
        Decl::Color(c)
        | Decl::BackgroundColor(c)
        | Decl::BorderTopColor(c)
        | Decl::BorderRightColor(c)
        | Decl::BorderBottomColor(c)
        | Decl::BorderLeftColor(c)
        | Decl::AccentColor(c)
        | Decl::TextDecorationColor(c)
        | Decl::LogicalColor(_, c) => color_has_role(c),
        Decl::OutlineColor(Some(c)) => color_has_role(c),
        Decl::BoxShadow(list) => list.iter().any(|s| color_has_role(&s.color)),
        Decl::Shadows(_, list) => list.iter().any(|s| color_has_role(&s.color)),
        _ => false,
    })
}

fn eval_lp_dim(v: schema::LengthPercentage, lens: &Lens, non_negative: bool) -> NucRnDim {
    match v {
        schema::LengthPercentage::Length(l) => {
            let val = len(l, lens);
            NucRnDim::pt(if non_negative { val.max(0.0) } else { val })
        }
        schema::LengthPercentage::Percent(p) => {
            NucRnDim::percent(if non_negative { p.max(0.0) } else { p })
        }
    }
}

fn eval_schema_dim(v: schema::Dimension, lens: &Lens, non_negative: bool) -> Option<NucRnDim> {
    match v {
        schema::Dimension::Auto => Some(NucRnDim::AUTO),
        schema::Dimension::Length(l) => {
            let val = len(l, lens);
            Some(NucRnDim::pt(if non_negative {
                val.max(0.0)
            } else {
                val
            }))
        }
        schema::Dimension::Percent(p) => Some(NucRnDim::percent(if non_negative {
            p.max(0.0)
        } else {
            p
        })),
        _ => None,
    }
}

fn eval_calc_dim(c: &schema::Calc, lens: &Lens, non_negative: bool) -> Option<NucRnDim> {
    if !c.has_percent() {
        let v = lens.eval(c);
        return Some(NucRnDim::pt(if non_negative { v.max(0.0) } else { v }));
    }
    match lens.resolve(c) {
        CalcExpr::Linear(pt, frac) => {
            if frac == 0.0 {
                Some(NucRnDim::pt(if non_negative { pt.max(0.0) } else { pt }))
            } else if pt == 0.0 {
                let pct = frac * 100.0;
                Some(NucRnDim::percent(if non_negative {
                    pct.max(0.0)
                } else {
                    pct
                }))
            } else {
                // Yoga does not support mixed length+percent calc(); evaluate constant term.
                Some(NucRnDim::pt(if non_negative { pt.max(0.0) } else { pt }))
            }
        }
        other => {
            let v = other.eval(0.0);
            Some(NucRnDim::pt(if non_negative { v.max(0.0) } else { v }))
        }
    }
}

fn extract_layout(
    decls: &[Decl],
    lens: &Lens,
    inherited: &Inherited,
    parent_inherited: &Inherited,
    patch: &mut NucRnStylePatch,
) {
    let mut border_width_vals: [Option<f32>; 4] = [None; 4];
    let mut has_border_decl = [false; 4];

    for d in decls {
        match d {
            Decl::Display(v) => {
                // Yoga has flex containers only. `block`, `inline-block`, `inline`, `flow-root` and `inline-flex`
                // are web-only in `@nucss/rn-lite`: the compiler drops them with a warning
                // (crates/css-compiler/src/profile.rs), and a value that arrives here anyway, through `var()` at
                // runtime or a sheet compiled for another profile, is dropped the same way as `grid`.
                let mapped = match v {
                    schema::Display::None => Some(NUC_RN_DISPLAY_NONE),
                    schema::Display::Contents => Some(NUC_RN_DISPLAY_CONTENTS),
                    schema::Display::Flex => Some(NUC_RN_DISPLAY_FLEX),
                    _ => None,
                };
                if let Some(m) = mapped {
                    patch.display = m;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_DISPLAY;
                }
            }
            Decl::Position(v) => {
                let mapped = match v {
                    schema::Position::Static => Some(NUC_RN_POSITION_STATIC),
                    schema::Position::Relative | schema::Position::Sticky => {
                        Some(NUC_RN_POSITION_RELATIVE)
                    }
                    schema::Position::Absolute | schema::Position::Fixed => {
                        Some(NUC_RN_POSITION_ABSOLUTE)
                    }
                    _ => None,
                };
                if let Some(m) = mapped {
                    patch.position = m;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_POSITION;
                }
            }
            Decl::FlexDirection(v) => {
                let mapped = match v {
                    schema::FlexDirection::Row => Some(NUC_RN_FLEX_DIR_ROW),
                    schema::FlexDirection::Column => Some(NUC_RN_FLEX_DIR_COLUMN),
                    schema::FlexDirection::RowReverse => Some(NUC_RN_FLEX_DIR_ROW_REVERSE),
                    schema::FlexDirection::ColumnReverse => Some(NUC_RN_FLEX_DIR_COLUMN_REVERSE),
                    _ => None,
                };
                if let Some(m) = mapped {
                    patch.flex_direction = m;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_FLEX_DIRECTION;
                }
            }
            Decl::FlexWrap(v) => {
                let mapped = match v {
                    schema::FlexWrap::NoWrap => Some(NUC_RN_FLEX_WRAP_NOWRAP),
                    schema::FlexWrap::Wrap => Some(NUC_RN_FLEX_WRAP_WRAP),
                    schema::FlexWrap::WrapReverse => Some(NUC_RN_FLEX_WRAP_WRAP_REVERSE),
                    _ => None,
                };
                if let Some(m) = mapped {
                    patch.flex_wrap = m;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_FLEX_WRAP;
                }
            }
            Decl::JustifyContent(v) => {
                let mapped = match v {
                    schema::AlignContent::FlexStart | schema::AlignContent::Start => {
                        Some(NUC_RN_JUSTIFY_FLEX_START)
                    }
                    schema::AlignContent::FlexEnd | schema::AlignContent::End => {
                        Some(NUC_RN_JUSTIFY_FLEX_END)
                    }
                    schema::AlignContent::Center => Some(NUC_RN_JUSTIFY_CENTER),
                    schema::AlignContent::SpaceBetween => Some(NUC_RN_JUSTIFY_SPACE_BETWEEN),
                    schema::AlignContent::SpaceAround => Some(NUC_RN_JUSTIFY_SPACE_AROUND),
                    schema::AlignContent::SpaceEvenly => Some(NUC_RN_JUSTIFY_SPACE_EVENLY),
                    _ => None,
                };
                if let Some(m) = mapped {
                    patch.justify_content = m;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_JUSTIFY_CONTENT;
                }
            }
            Decl::AlignItems(v) => {
                let mapped = match v {
                    schema::AlignItems::FlexStart
                    | schema::AlignItems::Start
                    | schema::AlignItems::SelfStart => Some(NUC_RN_ALIGN_ITEMS_FLEX_START),
                    schema::AlignItems::FlexEnd
                    | schema::AlignItems::End
                    | schema::AlignItems::SelfEnd => Some(NUC_RN_ALIGN_ITEMS_FLEX_END),
                    schema::AlignItems::Center => Some(NUC_RN_ALIGN_ITEMS_CENTER),
                    schema::AlignItems::Stretch | schema::AlignItems::Normal => {
                        Some(NUC_RN_ALIGN_ITEMS_STRETCH)
                    }
                    schema::AlignItems::Baseline => Some(NUC_RN_ALIGN_ITEMS_BASELINE),
                    _ => None,
                };
                if let Some(m) = mapped {
                    patch.align_items = m;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_ALIGN_ITEMS;
                }
            }
            Decl::AlignSelf(v) => {
                let mapped = match v {
                    schema::AlignSelf::Auto => Some(NUC_RN_ALIGN_SELF_AUTO),
                    schema::AlignSelf::FlexStart
                    | schema::AlignSelf::Start
                    | schema::AlignSelf::SelfStart => Some(NUC_RN_ALIGN_SELF_FLEX_START),
                    schema::AlignSelf::FlexEnd
                    | schema::AlignSelf::End
                    | schema::AlignSelf::SelfEnd => Some(NUC_RN_ALIGN_SELF_FLEX_END),
                    schema::AlignSelf::Center => Some(NUC_RN_ALIGN_SELF_CENTER),
                    schema::AlignSelf::Stretch | schema::AlignSelf::Normal => {
                        Some(NUC_RN_ALIGN_SELF_STRETCH)
                    }
                    schema::AlignSelf::Baseline => Some(NUC_RN_ALIGN_SELF_BASELINE),
                    _ => None,
                };
                if let Some(m) = mapped {
                    patch.align_self = m;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_ALIGN_SELF;
                }
            }
            Decl::AlignContent(v) => {
                let mapped = match v {
                    schema::AlignContent::FlexStart | schema::AlignContent::Start => {
                        Some(NUC_RN_ALIGN_CONTENT_FLEX_START)
                    }
                    schema::AlignContent::FlexEnd | schema::AlignContent::End => {
                        Some(NUC_RN_ALIGN_CONTENT_FLEX_END)
                    }
                    schema::AlignContent::Center => Some(NUC_RN_ALIGN_CONTENT_CENTER),
                    schema::AlignContent::Stretch => Some(NUC_RN_ALIGN_CONTENT_STRETCH),
                    schema::AlignContent::SpaceBetween => Some(NUC_RN_ALIGN_CONTENT_SPACE_BETWEEN),
                    schema::AlignContent::SpaceAround => Some(NUC_RN_ALIGN_CONTENT_SPACE_AROUND),
                    schema::AlignContent::SpaceEvenly => Some(NUC_RN_ALIGN_CONTENT_SPACE_EVENLY),
                    _ => None,
                };
                if let Some(m) = mapped {
                    patch.align_content = m;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_ALIGN_CONTENT;
                }
            }
            Decl::FlexGrow(v) => {
                patch.flex_grow = v.max(0.0);
                patch.present_layout_mask |= NUC_RN_LAYOUT_FLEX_GROW;
            }
            Decl::FlexShrink(v) => {
                patch.flex_shrink = v.max(0.0);
                patch.present_layout_mask |= NUC_RN_LAYOUT_FLEX_SHRINK;
            }
            Decl::FlexBasis(v) => {
                if let Some(dim) = eval_schema_dim(*v, lens, true) {
                    patch.flex_basis = dim;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_FLEX_BASIS;
                }
            }
            Decl::RowGap(v) => {
                patch.row_gap = eval_lp_dim(*v, lens, true);
                patch.present_layout_mask |= NUC_RN_LAYOUT_ROW_GAP;
            }
            Decl::ColumnGap(v) => {
                patch.column_gap = eval_lp_dim(*v, lens, true);
                patch.present_layout_mask |= NUC_RN_LAYOUT_COLUMN_GAP;
            }
            Decl::Width(v) => {
                if let Some(dim) = eval_schema_dim(*v, lens, true) {
                    patch.width = dim;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_WIDTH;
                }
            }
            Decl::Height(v) => {
                if let Some(dim) = eval_schema_dim(*v, lens, true) {
                    patch.height = dim;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_HEIGHT;
                }
            }
            Decl::MinWidth(v) => {
                if let Some(dim) = eval_schema_dim(*v, lens, true) {
                    patch.min_width = dim;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_MIN_WIDTH;
                }
            }
            Decl::MinHeight(v) => {
                if let Some(dim) = eval_schema_dim(*v, lens, true) {
                    patch.min_height = dim;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_MIN_HEIGHT;
                }
            }
            Decl::MaxWidth(v) => {
                if let Some(dim) = eval_schema_dim(*v, lens, true) {
                    patch.max_width = dim;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_MAX_WIDTH;
                }
            }
            Decl::MaxHeight(v) => {
                if let Some(dim) = eval_schema_dim(*v, lens, true) {
                    patch.max_height = dim;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_MAX_HEIGHT;
                }
            }
            Decl::AspectRatio(v) => {
                if v.is_finite() && *v > 0.0 {
                    patch.aspect_ratio = *v;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_ASPECT_RATIO;
                }
            }
            Decl::PaddingTop(v) => {
                patch.padding_top = eval_lp_dim(*v, lens, true);
                patch.present_layout_mask |= NUC_RN_LAYOUT_PADDING_TOP;
            }
            Decl::PaddingRight(v) => {
                patch.padding_right = eval_lp_dim(*v, lens, true);
                patch.present_layout_mask |= NUC_RN_LAYOUT_PADDING_RIGHT;
            }
            Decl::PaddingBottom(v) => {
                patch.padding_bottom = eval_lp_dim(*v, lens, true);
                patch.present_layout_mask |= NUC_RN_LAYOUT_PADDING_BOTTOM;
            }
            Decl::PaddingLeft(v) => {
                patch.padding_left = eval_lp_dim(*v, lens, true);
                patch.present_layout_mask |= NUC_RN_LAYOUT_PADDING_LEFT;
            }
            Decl::MarginTop(v) => {
                if let Some(dim) = eval_schema_dim(*v, lens, false) {
                    patch.margin_top = dim;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_MARGIN_TOP;
                }
            }
            Decl::MarginRight(v) => {
                if let Some(dim) = eval_schema_dim(*v, lens, false) {
                    patch.margin_right = dim;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_MARGIN_RIGHT;
                }
            }
            Decl::MarginBottom(v) => {
                if let Some(dim) = eval_schema_dim(*v, lens, false) {
                    patch.margin_bottom = dim;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_MARGIN_BOTTOM;
                }
            }
            Decl::MarginLeft(v) => {
                if let Some(dim) = eval_schema_dim(*v, lens, false) {
                    patch.margin_left = dim;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_MARGIN_LEFT;
                }
            }
            Decl::Top(v) => {
                if let Some(dim) = eval_schema_dim(*v, lens, false) {
                    patch.top = dim;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_TOP;
                }
            }
            Decl::Right(v) => {
                if let Some(dim) = eval_schema_dim(*v, lens, false) {
                    patch.right = dim;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_RIGHT;
                }
            }
            Decl::Bottom(v) => {
                if let Some(dim) = eval_schema_dim(*v, lens, false) {
                    patch.bottom = dim;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_BOTTOM;
                }
            }
            Decl::Left(v) => {
                if let Some(dim) = eval_schema_dim(*v, lens, false) {
                    patch.left = dim;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_LEFT;
                }
            }
            Decl::Overflow(v) | Decl::OverflowY(v) => {
                let mapped = match v {
                    schema::Overflow::Visible => Some(NUC_RN_OVERFLOW_VISIBLE),
                    schema::Overflow::Hidden | schema::Overflow::Clip => {
                        Some(NUC_RN_OVERFLOW_HIDDEN)
                    }
                    schema::Overflow::Scroll => Some(NUC_RN_OVERFLOW_SCROLL),
                    _ => None,
                };
                if let Some(m) = mapped {
                    patch.overflow = m;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_OVERFLOW;
                }
            }
            Decl::ZIndex(z) => match z {
                Some(v) => {
                    patch.z_index = *v;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_Z_INDEX;
                }
                None => {
                    patch.present_layout_mask &= !NUC_RN_LAYOUT_Z_INDEX;
                }
            },
            Decl::BoxSizing(v) => {
                let mapped = match v {
                    schema::BoxSizing::BorderBox => Some(NUC_RN_BOX_SIZING_BORDER_BOX),
                    schema::BoxSizing::ContentBox => Some(NUC_RN_BOX_SIZING_CONTENT_BOX),
                    _ => None,
                };
                if let Some(m) = mapped {
                    patch.box_sizing = m;
                    patch.present_layout_mask |= NUC_RN_LAYOUT_BOX_SIZING;
                }
            }
            Decl::BorderTopWidth(l) => {
                border_width_vals[0] = Some(len(*l, lens).max(0.0));
                has_border_decl[0] = true;
            }
            Decl::BorderRightWidth(l) => {
                border_width_vals[1] = Some(len(*l, lens).max(0.0));
                has_border_decl[1] = true;
            }
            Decl::BorderBottomWidth(l) => {
                border_width_vals[2] = Some(len(*l, lens).max(0.0));
                has_border_decl[2] = true;
            }
            Decl::BorderLeftWidth(l) => {
                border_width_vals[3] = Some(len(*l, lens).max(0.0));
                has_border_decl[3] = true;
            }
            Decl::BorderTopStyle(_) => has_border_decl[0] = true,
            Decl::BorderRightStyle(_) => has_border_decl[1] = true,
            Decl::BorderBottomStyle(_) => has_border_decl[2] = true,
            Decl::BorderLeftStyle(_) => has_border_decl[3] = true,
            Decl::Calc(prop, calc) => {
                let non_neg = !matches!(
                    prop,
                    StyleProp::MarginTop
                        | StyleProp::MarginRight
                        | StyleProp::MarginBottom
                        | StyleProp::MarginLeft
                        | StyleProp::Top
                        | StyleProp::Right
                        | StyleProp::Bottom
                        | StyleProp::Left
                );
                if let Some(dim) = eval_calc_dim(calc, lens, non_neg) {
                    match prop {
                        StyleProp::Width => {
                            patch.width = dim;
                            patch.present_layout_mask |= NUC_RN_LAYOUT_WIDTH;
                        }
                        StyleProp::Height => {
                            patch.height = dim;
                            patch.present_layout_mask |= NUC_RN_LAYOUT_HEIGHT;
                        }
                        StyleProp::MinWidth => {
                            patch.min_width = dim;
                            patch.present_layout_mask |= NUC_RN_LAYOUT_MIN_WIDTH;
                        }
                        StyleProp::MinHeight => {
                            patch.min_height = dim;
                            patch.present_layout_mask |= NUC_RN_LAYOUT_MIN_HEIGHT;
                        }
                        StyleProp::MaxWidth => {
                            patch.max_width = dim;
                            patch.present_layout_mask |= NUC_RN_LAYOUT_MAX_WIDTH;
                        }
                        StyleProp::MaxHeight => {
                            patch.max_height = dim;
                            patch.present_layout_mask |= NUC_RN_LAYOUT_MAX_HEIGHT;
                        }
                        StyleProp::FlexBasis => {
                            patch.flex_basis = dim;
                            patch.present_layout_mask |= NUC_RN_LAYOUT_FLEX_BASIS;
                        }
                        StyleProp::RowGap => {
                            patch.row_gap = dim;
                            patch.present_layout_mask |= NUC_RN_LAYOUT_ROW_GAP;
                        }
                        StyleProp::ColumnGap => {
                            patch.column_gap = dim;
                            patch.present_layout_mask |= NUC_RN_LAYOUT_COLUMN_GAP;
                        }
                        StyleProp::PaddingTop => {
                            patch.padding_top = dim;
                            patch.present_layout_mask |= NUC_RN_LAYOUT_PADDING_TOP;
                        }
                        StyleProp::PaddingRight => {
                            patch.padding_right = dim;
                            patch.present_layout_mask |= NUC_RN_LAYOUT_PADDING_RIGHT;
                        }
                        StyleProp::PaddingBottom => {
                            patch.padding_bottom = dim;
                            patch.present_layout_mask |= NUC_RN_LAYOUT_PADDING_BOTTOM;
                        }
                        StyleProp::PaddingLeft => {
                            patch.padding_left = dim;
                            patch.present_layout_mask |= NUC_RN_LAYOUT_PADDING_LEFT;
                        }
                        StyleProp::MarginTop => {
                            patch.margin_top = dim;
                            patch.present_layout_mask |= NUC_RN_LAYOUT_MARGIN_TOP;
                        }
                        StyleProp::MarginRight => {
                            patch.margin_right = dim;
                            patch.present_layout_mask |= NUC_RN_LAYOUT_MARGIN_RIGHT;
                        }
                        StyleProp::MarginBottom => {
                            patch.margin_bottom = dim;
                            patch.present_layout_mask |= NUC_RN_LAYOUT_MARGIN_BOTTOM;
                        }
                        StyleProp::MarginLeft => {
                            patch.margin_left = dim;
                            patch.present_layout_mask |= NUC_RN_LAYOUT_MARGIN_LEFT;
                        }
                        StyleProp::Top => {
                            patch.top = dim;
                            patch.present_layout_mask |= NUC_RN_LAYOUT_TOP;
                        }
                        StyleProp::Right => {
                            patch.right = dim;
                            patch.present_layout_mask |= NUC_RN_LAYOUT_RIGHT;
                        }
                        StyleProp::Bottom => {
                            patch.bottom = dim;
                            patch.present_layout_mask |= NUC_RN_LAYOUT_BOTTOM;
                        }
                        StyleProp::Left => {
                            patch.left = dim;
                            patch.present_layout_mask |= NUC_RN_LAYOUT_LEFT;
                        }
                        StyleProp::BorderTopWidth => {
                            border_width_vals[0] = Some(dim.value.max(0.0));
                            has_border_decl[0] = true;
                        }
                        StyleProp::BorderRightWidth => {
                            border_width_vals[1] = Some(dim.value.max(0.0));
                            has_border_decl[1] = true;
                        }
                        StyleProp::BorderBottomWidth => {
                            border_width_vals[2] = Some(dim.value.max(0.0));
                            has_border_decl[2] = true;
                        }
                        StyleProp::BorderLeftWidth => {
                            border_width_vals[3] = Some(dim.value.max(0.0));
                            has_border_decl[3] = true;
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    // Inherited / declared `direction` (including `direction: initial` resetting an RTL parent).
    let has_explicit_dir = decls.iter().any(|d| {
        matches!(
            d,
            Decl::Direction(_) | Decl::Wide(StyleProp::Direction, CssWide::Initial)
        )
    }) || inherited.direction() == schema::Direction::Rtl
        || inherited.direction() != parent_inherited.direction();
    if has_explicit_dir {
        patch.direction = match inherited.direction() {
            schema::Direction::Rtl => NUC_RN_DIRECTION_RTL,
            _ => NUC_RN_DIRECTION_LTR,
        };
        patch.present_layout_mask |= NUC_RN_LAYOUT_DIRECTION;
    }

    // CSS border widths: side with `none`/`hidden` (or no style) computes to 0;
    // side with a drawn style and no declared width computes to `MEDIUM` (3.0 pt).
    let (b_styles, _b_widths) = border_decls(decls);
    let side_bits = [
        NUC_RN_LAYOUT_BORDER_TOP_WIDTH,
        NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH,
        NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH,
        NUC_RN_LAYOUT_BORDER_LEFT_WIDTH,
    ];
    for side in 0..4 {
        let drawn = b_styles[side].is_some_and(|st| !no_border(st));
        if drawn {
            let w = border_width_vals[side].unwrap_or(MEDIUM);
            match side {
                0 => patch.border_top_width = w,
                1 => patch.border_right_width = w,
                2 => patch.border_bottom_width = w,
                _ => patch.border_left_width = w,
            }
            patch.present_layout_mask |= side_bits[side];
        } else if has_border_decl[side] && b_styles[side].is_some_and(no_border) {
            match side {
                0 => patch.border_top_width = 0.0,
                1 => patch.border_right_width = 0.0,
                2 => patch.border_bottom_width = 0.0,
                _ => patch.border_left_width = 0.0,
            }
            patch.present_layout_mask |= side_bits[side];
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn extract_visual(
    decls: &[Decl],
    visual_props: &[(StyleProp, StyleValue)],
    lens: &Lens,
    inherited: &Inherited,
    parent_inherited: &Inherited,
    vars: &Vars,
    kind: ComponentKind,
    dark: bool,
    high_contrast: bool,
    color_roles: &ColorRoles,
    env_deps: &mut u16,
    patch: &mut NucRnStylePatch,
    extras: &mut ResolvedExtras,
    out_channels: Option<&mut TransformChannels>,
) {
    let mut border_style_first: Option<u8> = None;

    for (prop, val) in visual_props {
        match prop {
            StyleProp::BackgroundColor => {
                if let Some(c) = color_roles.resolve_style_color(val, dark, high_contrast) {
                    patch.background_color = c;
                    patch.present_visual_mask |= NUC_RN_VISUAL_BACKGROUND_COLOR;
                }
            }
            StyleProp::BorderTopColor => {
                if let Some(c) = color_roles.resolve_style_color(val, dark, high_contrast) {
                    patch.border_top_color = c;
                    patch.present_visual_mask |= NUC_RN_VISUAL_BORDER_TOP_COLOR;
                }
            }
            StyleProp::BorderRightColor => {
                if let Some(c) = color_roles.resolve_style_color(val, dark, high_contrast) {
                    patch.border_right_color = c;
                    patch.present_visual_mask |= NUC_RN_VISUAL_BORDER_RIGHT_COLOR;
                }
            }
            StyleProp::BorderBottomColor => {
                if let Some(c) = color_roles.resolve_style_color(val, dark, high_contrast) {
                    patch.border_bottom_color = c;
                    patch.present_visual_mask |= NUC_RN_VISUAL_BORDER_BOTTOM_COLOR;
                }
            }
            StyleProp::BorderLeftColor => {
                if let Some(c) = color_roles.resolve_style_color(val, dark, high_contrast) {
                    patch.border_left_color = c;
                    patch.present_visual_mask |= NUC_RN_VISUAL_BORDER_LEFT_COLOR;
                }
            }
            StyleProp::BorderTopStyle
            | StyleProp::BorderRightStyle
            | StyleProp::BorderBottomStyle
            | StyleProp::BorderLeftStyle => {
                if border_style_first.is_none()
                    && let StyleValue::Keyword(code) = val
                    && let Some(bs) = map_line_style(*code)
                {
                    border_style_first = Some(bs);
                }
            }
            StyleProp::Opacity => {
                if let StyleValue::Number(v) = val {
                    patch.opacity = v.clamp(0.0, 1.0);
                    patch.present_visual_mask |= NUC_RN_VISUAL_OPACITY;
                }
            }
            StyleProp::BoxShadow => {
                if let StyleValue::Shadows(list) = val
                    && !list.is_empty()
                {
                    let mut out = Vec::with_capacity(list.len());
                    for s in list.iter() {
                        let color = color_roles
                            .resolve_color_value(&s.color, dark, high_contrast)
                            .unwrap_or(0xFF000000);
                        out.push(NucRnBoxShadow {
                            offset_x: s.x,
                            offset_y: s.y,
                            blur_radius: s.blur.max(0.0),
                            spread_distance: s.spread,
                            color,
                            inset: u8::from(s.inset),
                            _pad: [0; 3],
                        });
                    }
                    extras.box_shadows = out.into_boxed_slice();
                    patch.present_visual_mask |= NUC_RN_VISUAL_BOX_SHADOW;
                }
            }
            StyleProp::Filter => {
                if let StyleValue::Filters(list) = val
                    && !list.is_empty()
                {
                    let mut out = Vec::with_capacity(list.len());
                    for f in list.iter() {
                        if let Some(op) = map_filter(f, dark, high_contrast, color_roles) {
                            out.push(op);
                        }
                    }
                    if !out.is_empty() {
                        extras.filters = out.into_boxed_slice();
                        patch.present_visual_mask |= NUC_RN_VISUAL_FILTER;
                    }
                }
            }
            StyleProp::PointerEvents => {
                if let StyleValue::Keyword(code) = val {
                    let pe = if *code == schema::PointerEvents::None.code() {
                        NUC_RN_POINTER_EVENTS_NONE
                    } else {
                        NUC_RN_POINTER_EVENTS_AUTO
                    };
                    patch.pointer_events = pe;
                    patch.present_visual_mask |= NUC_RN_VISUAL_POINTER_EVENTS;
                }
            }
            StyleProp::BackfaceVisibility => {
                if let StyleValue::Keyword(code) = val {
                    patch.backface_visibility =
                        if *code == schema::BackfaceVisibility::Hidden.code() {
                            NUC_RN_BACKFACE_HIDDEN
                        } else {
                            NUC_RN_BACKFACE_VISIBLE
                        };
                    patch.present_visual_mask |= NUC_RN_VISUAL_BACKFACE_VISIBILITY;
                }
            }
            StyleProp::OutlineColor => {
                if let Some(c) = color_roles.resolve_style_color(val, dark, high_contrast) {
                    patch.outline_color = c;
                    patch.present_visual_mask |= NUC_RN_VISUAL_OUTLINE_COLOR;
                }
            }
            StyleProp::OutlineWidth => {
                if let StyleValue::Number(v) = val {
                    patch.outline_width = v.max(0.0);
                    patch.present_visual_mask |= NUC_RN_VISUAL_OUTLINE_WIDTH;
                }
            }
            StyleProp::OutlineStyle => {
                if let StyleValue::Keyword(code) = val
                    && let Some(os) = map_line_style(*code)
                {
                    patch.outline_style = os;
                    patch.present_visual_mask |= NUC_RN_VISUAL_OUTLINE_STYLE;
                }
            }
            StyleProp::OutlineOffset => {
                if let StyleValue::Number(v) = val {
                    patch.outline_offset = *v;
                    patch.present_visual_mask |= NUC_RN_VISUAL_OUTLINE_OFFSET;
                }
            }
            StyleProp::AccentColor => {
                if let Some(c) = color_roles.resolve_style_color(val, dark, high_contrast) {
                    patch.tint_color = c;
                    patch.present_visual_mask |= NUC_RN_VISUAL_TINT_COLOR;
                }
            }
            StyleProp::ObjectFit => {
                // Synced with `rn-tooling`: COVER=0, CONTAIN=1, FILL=2, NONE=3 (no SCALE_DOWN).
                if let StyleValue::Keyword(code) = val
                    && let Some(of) = map_object_fit(*code)
                {
                    patch.object_fit = of;
                    patch.present_visual_mask |= NUC_RN_VISUAL_OBJECT_FIT;
                }
            }
            StyleProp::Visibility => {
                if let StyleValue::Keyword(code) = val {
                    patch.visibility = if *code == schema::Visibility::Visible.code() {
                        NUC_RN_VISIBILITY_VISIBLE
                    } else {
                        NUC_RN_VISIBILITY_HIDDEN
                    };
                    patch.present_visual_mask |= NUC_RN_VISUAL_VISIBILITY;
                }
            }
            StyleProp::MixBlendMode => {
                if let StyleValue::Keyword(code) = val {
                    patch.mix_blend_mode = (*code).min(u16::from(u8::MAX)) as u8;
                    patch.present_visual_mask |= NUC_RN_VISUAL_MIX_BLEND_MODE;
                }
            }
            _ => {}
        }
    }

    if let Some(bs) = border_style_first {
        patch.border_style = bs;
        patch.present_visual_mask |= NUC_RN_VISUAL_BORDER_STYLE;
    }

    // Inherited `pointer-events: none` and `visibility: hidden` even on kinds whose catalog list
    // might not include them (e.g. `TextSpan`), plus explicit `pointer-events: auto` overrides
    // (such as an interactive descendant inside a `pointer-events: none` ancestor).
    if inherited.no_pointer() && (patch.present_visual_mask & NUC_RN_VISUAL_POINTER_EVENTS) == 0 {
        patch.pointer_events = NUC_RN_POINTER_EVENTS_NONE;
        patch.present_visual_mask |= NUC_RN_VISUAL_POINTER_EVENTS;
    } else if !inherited.no_pointer()
        && (patch.present_visual_mask & NUC_RN_VISUAL_POINTER_EVENTS) == 0
        && (parent_inherited.no_pointer()
            || decls
                .iter()
                .any(|d| matches!(d, Decl::PointerEvents(schema::PointerEvents::Auto))))
    {
        patch.pointer_events = NUC_RN_POINTER_EVENTS_AUTO;
        patch.present_visual_mask |= NUC_RN_VISUAL_POINTER_EVENTS;
    }
    if inherited.hidden() && (patch.present_visual_mask & NUC_RN_VISUAL_VISIBILITY) == 0 {
        patch.visibility = NUC_RN_VISIBILITY_HIDDEN;
        patch.present_visual_mask |= NUC_RN_VISUAL_VISIBILITY;
    }

    // Inherited/declared `accent-color` / `--glass-tint` for tint targets (`LiquidGlass`, `Symbol`, `Switch`, `Image`).
    let current_col = if *inherited.color() == StyleValue::Null {
        &css_paint::ROOT_COLOR
    } else {
        inherited.color()
    };
    if kind.is_tint_target() && (patch.present_visual_mask & NUC_RN_VISUAL_TINT_COLOR) == 0 {
        let acc = inherited.accent_color();
        if *acc != StyleValue::Null {
            if style_value_reads_scheme(acc) {
                *env_deps |= DEP_SCHEME;
            }
            if let Some(argb) = color_roles.resolve_style_color(acc, dark, high_contrast) {
                patch.tint_color = argb;
                patch.present_visual_mask |= NUC_RN_VISUAL_TINT_COLOR;
            }
        }
    }
    if kind == ComponentKind::LiquidGlass
        && let Some(glass_tint) = vars.get("--glass-tint")
    {
        let (opt_argb, reads_scheme) = resolve_components_as_color(
            glass_tint,
            vars,
            current_col,
            dark,
            high_contrast,
            color_roles,
        );
        if reads_scheme {
            *env_deps |= DEP_SCHEME;
        }
        if let Some(argb) = opt_argb {
            patch.tint_color = argb;
            patch.present_visual_mask |= NUC_RN_VISUAL_TINT_COLOR;
        }
    }

    // Pre-layout percentage-preserving extraction directly from `decls`:
    // 1) `border-*-radius` (RN accepts both `pt` and `%`).
    // 2) `perspective` + `translate` + `rotate` + `scale` + `transform` (CSS Transforms L2 order).
    // 3) `transform-origin` (`pt` / `%` + `z`).
    extract_radii_and_transforms(decls, lens, patch, extras, out_channels);
}

fn extract_radii_and_transforms(
    decls: &[Decl],
    lens: &Lens,
    patch: &mut NucRnStylePatch,
    extras: &mut ResolvedExtras,
    out_channels: Option<&mut TransformChannels>,
) {
    let mut perspective_decl: Option<Option<f32>> = None;
    let mut translate_ops: Option<Vec<NucRnTransformOp>> = None;
    let mut rotate_ops: Option<Vec<NucRnTransformOp>> = None;
    let mut scale_ops: Option<Vec<NucRnTransformOp>> = None;
    let mut transform_ops: Option<Vec<NucRnTransformOp>> = None;
    let mut origin: Option<NucRnTransformOrigin> = None;

    for d in decls {
        match d {
            Decl::BorderTopLeftRadius(l) => {
                patch.border_top_left_radius = NucRnDim::pt(len(*l, lens).max(0.0));
                patch.present_visual_mask |= NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS;
            }
            Decl::BorderTopRightRadius(l) => {
                patch.border_top_right_radius = NucRnDim::pt(len(*l, lens).max(0.0));
                patch.present_visual_mask |= NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS;
            }
            Decl::BorderBottomRightRadius(l) => {
                patch.border_bottom_right_radius = NucRnDim::pt(len(*l, lens).max(0.0));
                patch.present_visual_mask |= NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS;
            }
            Decl::BorderBottomLeftRadius(l) => {
                patch.border_bottom_left_radius = NucRnDim::pt(len(*l, lens).max(0.0));
                patch.present_visual_mask |= NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS;
            }
            Decl::Radius(prop, h, _v) => {
                let dim = eval_lp_dim(*h, lens, true);
                set_radius_field(*prop, dim, patch);
            }
            Decl::RadiusCalc(prop, h, _v) => {
                if let Some(dim) = eval_calc_dim(h, lens, true) {
                    set_radius_field(*prop, dim, patch);
                }
            }
            Decl::Perspective(opt_len) => {
                perspective_decl = Some(opt_len.map(|l| len(l, lens).max(0.0)));
            }
            Decl::Transform(ops) => {
                let mut out = Vec::with_capacity(ops.len());
                for op in ops {
                    match *op {
                        TransformOp::Translate(x, y) => out.push(NucRnTransformOp {
                            kind: NUC_RN_TRANSFORM_TRANSLATE,
                            x_unit: NUC_RN_DIM_PT,
                            y_unit: NUC_RN_DIM_PT,
                            _pad: 0,
                            a: len(x, lens),
                            b: len(y, lens),
                            c: 0.0,
                            d: 0.0,
                        }),
                        TransformOp::Scale(sx, sy) => out.push(NucRnTransformOp {
                            kind: NUC_RN_TRANSFORM_SCALE,
                            x_unit: 0,
                            y_unit: 0,
                            _pad: 0,
                            a: sx,
                            b: sy,
                            c: 1.0,
                            d: 0.0,
                        }),
                        TransformOp::Rotate(deg) => out.push(NucRnTransformOp {
                            kind: NUC_RN_TRANSFORM_ROTATE,
                            x_unit: 0,
                            y_unit: 0,
                            _pad: 0,
                            a: 0.0,
                            b: 0.0,
                            c: 1.0,
                            d: deg,
                        }),
                    }
                }
                transform_ops = Some(out);
            }
            Decl::Transforms(prop, fns) => {
                let mut out = Vec::with_capacity(fns.len());
                for f in fns {
                    push_transform_fn(f, lens, &mut out);
                }
                match prop {
                    StyleProp::Translate => translate_ops = Some(out),
                    StyleProp::Rotate => rotate_ops = Some(out),
                    StyleProp::Scale => scale_ops = Some(out),
                    StyleProp::Transform => transform_ops = Some(out),
                    _ => {}
                }
            }
            Decl::TransformOrigin(pos, z) => {
                origin = Some(NucRnTransformOrigin {
                    x: position_axis_to_dim(pos.x, lens),
                    y: position_axis_to_dim(pos.y, lens),
                    z: len(*z, lens),
                    _pad: 0,
                });
            }
            Decl::Wide(prop, _) => match prop {
                StyleProp::BorderTopLeftRadius => {
                    patch.present_visual_mask &= !NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS;
                }
                StyleProp::BorderTopRightRadius => {
                    patch.present_visual_mask &= !NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS;
                }
                StyleProp::BorderBottomRightRadius => {
                    patch.present_visual_mask &= !NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS;
                }
                StyleProp::BorderBottomLeftRadius => {
                    patch.present_visual_mask &= !NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS;
                }
                StyleProp::Perspective => perspective_decl = None,
                StyleProp::Translate => translate_ops = None,
                StyleProp::Rotate => rotate_ops = None,
                StyleProp::Scale => scale_ops = None,
                StyleProp::Transform => transform_ops = None,
                StyleProp::TransformOrigin => origin = None,
                _ => {}
            },
            _ => {}
        }
    }

    // Compose transforms per CSS Transforms L2:
    // `perspective` first, then `translate`, `rotate`, `scale`, then `transform` list.
    let mut combined: Vec<NucRnTransformOp> = Vec::new();
    let persp_pos = perspective_decl.flatten().filter(|d| d.is_finite() && *d > 0.0);
    if let Some(dist) = persp_pos {
        combined.push(NucRnTransformOp {
            kind: NUC_RN_TRANSFORM_PERSPECTIVE,
            x_unit: 0,
            y_unit: 0,
            _pad: 0,
            a: dist,
            b: 0.0,
            c: 0.0,
            d: 0.0,
        });
    }
    if let Some(ops) = &translate_ops {
        combined.extend_from_slice(ops);
    }
    if let Some(ops) = &rotate_ops {
        combined.extend_from_slice(ops);
    }
    if let Some(ops) = &scale_ops {
        combined.extend_from_slice(ops);
    }
    if let Some(ops) = &transform_ops {
        combined.extend_from_slice(ops);
    }
    if !combined.is_empty() {
        extras.transforms = combined.into_boxed_slice();
        patch.present_visual_mask |= NUC_RN_VISUAL_TRANSFORM;
    }
    if let Some(ch) = out_channels {
        ch.perspective = persp_pos.map(f32::to_bits);
        ch.translate = translate_ops.filter(|v| !v.is_empty()).map(Vec::into_boxed_slice);
        ch.rotate = rotate_ops.filter(|v| !v.is_empty()).map(Vec::into_boxed_slice);
        ch.scale = scale_ops.filter(|v| !v.is_empty()).map(Vec::into_boxed_slice);
        ch.transform = transform_ops.filter(|v| !v.is_empty()).map(Vec::into_boxed_slice);
    }

    if let Some(orig) = origin {
        patch.transform_origin = orig;
        patch.present_visual_mask |= NUC_RN_VISUAL_TRANSFORM_ORIGIN;
    }
}

fn set_radius_field(prop: StyleProp, dim: NucRnDim, patch: &mut NucRnStylePatch) {
    match prop {
        StyleProp::BorderTopLeftRadius => {
            patch.border_top_left_radius = dim;
            patch.present_visual_mask |= NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS;
        }
        StyleProp::BorderTopRightRadius => {
            patch.border_top_right_radius = dim;
            patch.present_visual_mask |= NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS;
        }
        StyleProp::BorderBottomRightRadius => {
            patch.border_bottom_right_radius = dim;
            patch.present_visual_mask |= NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS;
        }
        StyleProp::BorderBottomLeftRadius => {
            patch.border_bottom_left_radius = dim;
            patch.present_visual_mask |= NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS;
        }
        _ => {}
    }
}

fn position_axis_to_dim(axis: schema::background::PositionAxis, lens: &Lens) -> NucRnDim {
    match axis.offset {
        schema::LengthPercentage::Percent(p) => {
            NucRnDim::percent(if axis.from_end { 100.0 - p } else { p })
        }
        schema::LengthPercentage::Length(l) => {
            let v = len(l, lens);
            if axis.from_end && v == 0.0 {
                NucRnDim::percent(100.0)
            } else {
                NucRnDim::pt(v)
            }
        }
    }
}

fn push_transform_fn(f: &TransformFn, lens: &Lens, out: &mut Vec<NucRnTransformOp>) {
    match f {
        TransformFn::Translate(x, y, z) => {
            let dx = eval_calc_dim(x, lens, false).unwrap_or(NucRnDim::pt(0.0));
            let dy = eval_calc_dim(y, lens, false).unwrap_or(NucRnDim::pt(0.0));
            let dz = lens.eval(z);
            out.push(NucRnTransformOp {
                kind: NUC_RN_TRANSFORM_TRANSLATE,
                x_unit: dx.unit,
                y_unit: dy.unit,
                _pad: 0,
                a: dx.value,
                b: dy.value,
                c: dz,
                d: 0.0,
            });
        }
        TransformFn::Scale(sx, sy, sz) => {
            out.push(NucRnTransformOp {
                kind: NUC_RN_TRANSFORM_SCALE,
                x_unit: 0,
                y_unit: 0,
                _pad: 0,
                a: *sx,
                b: *sy,
                c: *sz,
                d: 0.0,
            });
        }
        TransformFn::Rotate(ax, ay, az, deg) => {
            out.push(NucRnTransformOp {
                kind: NUC_RN_TRANSFORM_ROTATE,
                x_unit: 0,
                y_unit: 0,
                _pad: 0,
                a: *ax,
                b: *ay,
                c: *az,
                d: *deg,
            });
        }
        TransformFn::Skew(sx, sy) => {
            out.push(NucRnTransformOp {
                kind: NUC_RN_TRANSFORM_SKEW,
                x_unit: 0,
                y_unit: 0,
                _pad: 0,
                a: *sx,
                b: *sy,
                c: 0.0,
                d: 0.0,
            });
        }
        TransformFn::Perspective(Some(calc)) => {
            let dist = lens.eval(calc);
            if dist > 0.0 {
                out.push(NucRnTransformOp {
                    kind: NUC_RN_TRANSFORM_PERSPECTIVE,
                    x_unit: 0,
                    y_unit: 0,
                    _pad: 0,
                    a: dist,
                    b: 0.0,
                    c: 0.0,
                    d: 0.0,
                });
            }
        }
        TransformFn::Perspective(None) => {}
        TransformFn::Matrix(m) => {
            // 2D matrix [a, b, c, d, e, f] -> 4 column-major 4x4 columns.
            let cols = [
                [m[0], m[1], 0.0, 0.0],
                [m[2], m[3], 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [m[4], m[5], 0.0, 1.0],
            ];
            for (ci, col) in cols.iter().enumerate() {
                out.push(NucRnTransformOp {
                    kind: NUC_RN_TRANSFORM_MATRIX_COL,
                    x_unit: ci as u8,
                    y_unit: 0,
                    _pad: 0,
                    a: col[0],
                    b: col[1],
                    c: col[2],
                    d: col[3],
                });
            }
        }
        TransformFn::Matrix3d(m) => {
            for ci in 0..4usize {
                let base = ci * 4;
                out.push(NucRnTransformOp {
                    kind: NUC_RN_TRANSFORM_MATRIX_COL,
                    x_unit: ci as u8,
                    y_unit: 0,
                    _pad: 0,
                    a: m[base],
                    b: m[base + 1],
                    c: m[base + 2],
                    d: m[base + 3],
                });
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn extract_text(
    decls: &[Decl],
    visual_props: &[(StyleProp, StyleValue)],
    inherited: &Inherited,
    own_em: f32,
    rtl: bool,
    kind: ComponentKind,
    font_scale: f32,
    dark: bool,
    high_contrast: bool,
    color_roles: &ColorRoles,
    patch: &mut NucRnStylePatch,
    extras: &mut ResolvedExtras,
) {
    if !kind.inherits_color_target() {
        return;
    }

    // For `Svg`, `Symbol`, `ActivityIndicator`: emit inherited/declared `color` only.
    if !kind.is_text_like() {
        if *inherited.color() != StyleValue::Null
            && let Some(c) =
                color_roles.resolve_style_color(inherited.color(), dark, high_contrast)
        {
            patch.color = c;
            patch.present_text_mask |= NUC_RN_TEXT_COLOR;
        }
        return;
    }

    // `none` has paint code zero and is omitted from visual_props. An
    // explicit `auto` without a parent constraint means selectable text,
    // whereas an unstyled Paragraph must retain its native selectable prop.
    if kind == ComponentKind::Text {
        let selection = inherited.selection_constraint();
        if selection.is_some() || decls.iter().any(|d| d.prop() == StyleProp::UserSelect) {
            patch.user_select = match selection {
                Some(schema::UserSelect::None) => NUC_RN_USER_SELECT_NONE,
                Some(schema::UserSelect::All) => NUC_RN_USER_SELECT_ALL,
                _ => NUC_RN_USER_SELECT_TEXT,
            };
            patch.present_text_mask |= NUC_RN_TEXT_USER_SELECT;
        }
    }

    let mut font_variant: u32 = 0;

    for (prop, val) in visual_props {
        match prop {
            StyleProp::Color => {
                if let Some(c) = color_roles.resolve_style_color(val, dark, high_contrast) {
                    patch.color = c;
                    patch.present_text_mask |= NUC_RN_TEXT_COLOR;
                }
            }
            StyleProp::FontFamily => {
                if let StyleValue::Families(list) = val
                    && let Some(first) = list.first()
                {
                    let name = match first {
                        Family::Named(s) => s.to_string(),
                        Family::Generic(g) => generic_font_name(*g).to_owned(),
                    };
                    if !name.is_empty() {
                        patch.font_family_is_generic =
                            u32::from(matches!(first, Family::Generic(_)));
                        extras.font_family = Some(name.into_boxed_str());
                        patch.present_text_mask |= NUC_RN_TEXT_FONT_FAMILY;
                    }
                }
            }
            StyleProp::FontSize => {
                let sz = match val {
                    StyleValue::Number(v) => Some(*v),
                    StyleValue::TextStyle(ts) => Some(text_style_size(*ts, font_scale)),
                    _ => None,
                };
                if let Some(sz) = sz {
                    patch.font_size = sz;
                    patch.present_text_mask |= NUC_RN_TEXT_FONT_SIZE;
                }
            }
            StyleProp::FontWeight => {
                let w = match val {
                    StyleValue::Number(v) => Some(v.clamp(1.0, 1000.0).round() as u16),
                    StyleValue::TextStyle(TextStyle::Headline) => Some(600),
                    StyleValue::TextStyle(_) => Some(400),
                    _ => None,
                };
                if let Some(w) = w {
                    patch.font_weight = w;
                    patch.present_text_mask |= NUC_RN_TEXT_FONT_WEIGHT;
                }
            }
            StyleProp::FontStyle => {
                if let StyleValue::Keyword(code) = val {
                    patch.font_style = if *code == schema::FontStyle::Italic.code() {
                        NUC_RN_FONT_STYLE_ITALIC
                    } else {
                        NUC_RN_FONT_STYLE_NORMAL
                    };
                    patch.present_text_mask |= NUC_RN_TEXT_FONT_STYLE;
                }
            }
            StyleProp::LineHeight => {
                let lh = match val {
                    StyleValue::Number(px) => Some(*px),
                    StyleValue::Em(mult) => Some(*mult * own_em),
                    _ => None,
                };
                if let Some(lh) = lh {
                    patch.line_height = lh;
                    patch.present_text_mask |= NUC_RN_TEXT_LINE_HEIGHT;
                }
            }
            StyleProp::LetterSpacing => {
                let ls = match val {
                    StyleValue::Number(px) => Some(*px),
                    StyleValue::Em(mult) => Some(*mult * own_em),
                    _ => None,
                };
                if let Some(ls) = ls {
                    patch.letter_spacing = ls;
                    patch.present_text_mask |= NUC_RN_TEXT_LETTER_SPACING;
                }
            }
            StyleProp::TextAlign => {
                if let StyleValue::Keyword(code) = val {
                    let ta = match schema::TextAlign::from_code(*code) {
                        schema::TextAlign::Start => {
                            if rtl {
                                NUC_RN_TEXT_ALIGN_RIGHT
                            } else {
                                NUC_RN_TEXT_ALIGN_LEFT
                            }
                        }
                        schema::TextAlign::End => {
                            if rtl {
                                NUC_RN_TEXT_ALIGN_LEFT
                            } else {
                                NUC_RN_TEXT_ALIGN_RIGHT
                            }
                        }
                        schema::TextAlign::Left => NUC_RN_TEXT_ALIGN_LEFT,
                        schema::TextAlign::Right => NUC_RN_TEXT_ALIGN_RIGHT,
                        schema::TextAlign::Center => NUC_RN_TEXT_ALIGN_CENTER,
                        schema::TextAlign::Justify => NUC_RN_TEXT_ALIGN_JUSTIFY,
                        _ => NUC_RN_TEXT_ALIGN_AUTO,
                    };
                    patch.text_align = ta;
                    patch.present_text_mask |= NUC_RN_TEXT_TEXT_ALIGN;
                }
            }
            StyleProp::TextTransform => {
                if let StyleValue::Keyword(code) = val {
                    patch.text_transform = match schema::TextTransform::from_code(*code) {
                        schema::TextTransform::Uppercase => NUC_RN_TEXT_TRANSFORM_UPPERCASE,
                        schema::TextTransform::Lowercase => NUC_RN_TEXT_TRANSFORM_LOWERCASE,
                        schema::TextTransform::Capitalize => NUC_RN_TEXT_TRANSFORM_CAPITALIZE,
                        _ => NUC_RN_TEXT_TRANSFORM_NONE,
                    };
                    patch.present_text_mask |= NUC_RN_TEXT_TEXT_TRANSFORM;
                }
            }
            StyleProp::TextDecorationLine => {
                if let StyleValue::Keyword(bits) = val {
                    let mut rn_bits = 0u8;
                    if (*bits & schema::TextDecorationLine::UNDERLINE) != 0 {
                        rn_bits |= NUC_RN_TEXT_DECORATION_LINE_UNDERLINE;
                    }
                    if (*bits & schema::TextDecorationLine::LINE_THROUGH) != 0 {
                        rn_bits |= NUC_RN_TEXT_DECORATION_LINE_LINE_THROUGH;
                    }
                    patch.text_decoration_line = rn_bits;
                    patch.present_text_mask |= NUC_RN_TEXT_TEXT_DECORATION_LINE;
                }
            }
            StyleProp::TextDecorationColor => {
                if let Some(c) = color_roles.resolve_style_color(val, dark, high_contrast) {
                    patch.text_decoration_color = c;
                    patch.present_text_mask |= NUC_RN_TEXT_TEXT_DECORATION_COLOR;
                }
            }
            StyleProp::TextDecorationStyle => {
                if let StyleValue::Keyword(code) = val {
                    patch.text_decoration_style =
                        match schema::TextDecorationStyle::from_code(*code) {
                            schema::TextDecorationStyle::Double => {
                                NUC_RN_TEXT_DECORATION_STYLE_DOUBLE
                            }
                            schema::TextDecorationStyle::Dotted => {
                                NUC_RN_TEXT_DECORATION_STYLE_DOTTED
                            }
                            schema::TextDecorationStyle::Dashed => {
                                NUC_RN_TEXT_DECORATION_STYLE_DASHED
                            }
                            _ => NUC_RN_TEXT_DECORATION_STYLE_SOLID,
                        };
                    patch.present_text_mask |= NUC_RN_TEXT_TEXT_DECORATION_STYLE;
                }
            }
            StyleProp::TextShadow => {
                if let StyleValue::Shadows(list) = val
                    && let Some(first) = list.first()
                {
                    let color = color_roles
                        .resolve_color_value(&first.color, dark, high_contrast)
                        .unwrap_or(0xFF000000);
                    patch.text_shadow = NucRnTextShadow {
                        offset_x: first.x,
                        offset_y: first.y,
                        radius: first.blur.max(0.0),
                        color,
                    };
                    patch.present_text_mask |= NUC_RN_TEXT_TEXT_SHADOW;
                }
            }
            StyleProp::LineClamp => {
                if let StyleValue::Int(n) = val
                    && *n > 0
                {
                    patch.line_clamp = *n;
                    patch.present_text_mask |= NUC_RN_TEXT_LINE_CLAMP;
                }
            }
            StyleProp::FontVariantCaps => {
                if let StyleValue::Keyword(code) = val
                    && *code == FontVariantCaps::SmallCaps.code()
                {
                    font_variant |= NUC_RN_FONT_VARIANT_SMALL_CAPS;
                }
            }
            StyleProp::FontVariantNumeric => {
                if let StyleValue::Keyword(bits) = val {
                    if (*bits & FontVariantNumeric::OLDSTYLE_NUMS) != 0 {
                        font_variant |= NUC_RN_FONT_VARIANT_OLDSTYLE_NUMS;
                    }
                    if (*bits & FontVariantNumeric::LINING_NUMS) != 0 {
                        font_variant |= NUC_RN_FONT_VARIANT_LINING_NUMS;
                    }
                    if (*bits & FontVariantNumeric::TABULAR_NUMS) != 0 {
                        font_variant |= NUC_RN_FONT_VARIANT_TABULAR_NUMS;
                    }
                    if (*bits & FontVariantNumeric::PROPORTIONAL_NUMS) != 0 {
                        font_variant |= NUC_RN_FONT_VARIANT_PROPORTIONAL_NUMS;
                    }
                }
            }
            StyleProp::TextOverflow => {
                if let StyleValue::Keyword(code) = val {
                    patch.text_overflow = if *code == schema::TextOverflow::Ellipsis.code() {
                        NUC_RN_TEXT_OVERFLOW_ELLIPSIS
                    } else {
                        NUC_RN_TEXT_OVERFLOW_CLIP
                    };
                    patch.present_text_mask |= NUC_RN_TEXT_TEXT_OVERFLOW;
                }
            }
            StyleProp::TextWrapMode => {
                if let StyleValue::Keyword(code) = val {
                    patch.text_wrap_mode = if *code == schema::TextWrapMode::Nowrap.code() {
                        NUC_RN_TEXT_WRAP_NOWRAP
                    } else {
                        NUC_RN_TEXT_WRAP_WRAP
                    };
                    patch.present_text_mask |= NUC_RN_TEXT_TEXT_WRAP_MODE;
                }
            }
            _ => {}
        }
    }

    if font_variant != 0 {
        patch.font_variant = font_variant;
        patch.present_text_mask |= NUC_RN_TEXT_FONT_VARIANT;
    }

    // Explicit `text-overflow: clip` or `text-wrap-mode: wrap` declarations (which `css-paint`
    // folds to initial `Null`) still set the corresponding mask bits when explicitly declared.
    for d in decls {
        match d {
            Decl::TextOverflow(v) => {
                patch.text_overflow = match v {
                    schema::TextOverflow::Ellipsis => NUC_RN_TEXT_OVERFLOW_ELLIPSIS,
                    _ => NUC_RN_TEXT_OVERFLOW_CLIP,
                };
                patch.present_text_mask |= NUC_RN_TEXT_TEXT_OVERFLOW;
            }
            Decl::TextWrapMode(v) => {
                patch.text_wrap_mode = match v {
                    schema::TextWrapMode::Nowrap => NUC_RN_TEXT_WRAP_NOWRAP,
                    _ => NUC_RN_TEXT_WRAP_WRAP,
                };
                patch.present_text_mask |= NUC_RN_TEXT_TEXT_WRAP_MODE;
            }
            _ => {}
        }
    }
}

fn map_line_style(code: u16) -> Option<u8> {
    match schema::LineStyle::from_code(code) {
        schema::LineStyle::Solid => Some(NUC_RN_BORDER_STYLE_SOLID),
        schema::LineStyle::Dotted => Some(NUC_RN_BORDER_STYLE_DOTTED),
        schema::LineStyle::Dashed => Some(NUC_RN_BORDER_STYLE_DASHED),
        _ => None,
    }
}

fn map_object_fit(code: u16) -> Option<u8> {
    match schema::ObjectFit::from_code(code) {
        schema::ObjectFit::Cover => Some(NUC_RN_OBJECT_FIT_COVER),
        schema::ObjectFit::Contain => Some(NUC_RN_OBJECT_FIT_CONTAIN),
        schema::ObjectFit::Fill => Some(NUC_RN_OBJECT_FIT_FILL),
        schema::ObjectFit::None => Some(NUC_RN_OBJECT_FIT_NONE),
        // `scale-down` is intentionally omitted to match `rn-tooling` warning+drop.
        _ => None,
    }
}

fn map_filter(
    f: &Filter,
    dark: bool,
    high_contrast: bool,
    color_roles: &ColorRoles,
) -> Option<NucRnFilterOp> {
    let mk = |kind: u8, a: f32, b: f32, c: f32, color: u32| NucRnFilterOp {
        kind,
        _pad: [0; 3],
        a,
        b,
        c,
        color,
    };
    match f {
        Filter::Blur(r) => Some(mk(NUC_RN_FILTER_BLUR, *r, 0.0, 0.0, 0)),
        Filter::Brightness(v) => Some(mk(NUC_RN_FILTER_BRIGHTNESS, *v, 0.0, 0.0, 0)),
        Filter::Contrast(v) => Some(mk(NUC_RN_FILTER_CONTRAST, *v, 0.0, 0.0, 0)),
        Filter::DropShadow { x, y, blur, color } => {
            let argb = color_roles
                .resolve_color_value(color, dark, high_contrast)
                .unwrap_or(0xFF000000);
            Some(mk(NUC_RN_FILTER_DROP_SHADOW, *x, *y, *blur, argb))
        }
        Filter::Grayscale(v) => Some(mk(NUC_RN_FILTER_GRAYSCALE, *v, 0.0, 0.0, 0)),
        Filter::HueRotate(deg) => Some(mk(NUC_RN_FILTER_HUE_ROTATE, *deg, 0.0, 0.0, 0)),
        Filter::Invert(v) => Some(mk(NUC_RN_FILTER_INVERT, *v, 0.0, 0.0, 0)),
        Filter::Opacity(v) => Some(mk(NUC_RN_FILTER_OPACITY, *v, 0.0, 0.0, 0)),
        Filter::Saturate(v) => Some(mk(NUC_RN_FILTER_SATURATE, *v, 0.0, 0.0, 0)),
        Filter::Sepia(v) => Some(mk(NUC_RN_FILTER_SEPIA, *v, 0.0, 0.0, 0)),
        Filter::Material { .. } => None,
    }
}

fn generic_font_name(g: FontGeneric) -> &'static str {
    match g {
        FontGeneric::SystemUi | FontGeneric::UiSansSerif => "System",
        FontGeneric::SansSerif => "sans-serif",
        FontGeneric::Serif | FontGeneric::UiSerif => "serif",
        FontGeneric::Monospace | FontGeneric::UiMonospace => "monospace",
        FontGeneric::UiRounded => "ui-rounded",
        _ => "System",
    }
}

fn resolve_components_as_color(
    comps: &[Component],
    vars: &Vars,
    current_col: &StyleValue,
    dark: bool,
    high_contrast: bool,
    color_roles: &ColorRoles,
) -> (Option<u32>, bool) {
    let pending = [Decl::Pending {
        prop: StyleProp::Color,
        from: "color".to_owned(),
        value: comps.to_vec(),
    }];
    let res = resolve_with_dir(&pending, vars, dark, false);
    let mut reads_scheme = res.reads_scheme;
    for d in res.decls.iter() {
        if let Decl::Color(c) = d {
            let sv = css_paint::color_value(c, current_col);
            reads_scheme |= style_value_reads_scheme(&sv);
            return (
                color_roles.resolve_style_color(&sv, dark, high_contrast),
                reads_scheme,
            );
        }
    }
    (None, reads_scheme)
}

/// Evaluates a computed CSS custom property for `nuc_rn_get_var` (Wave 2 `useCSSVariable`).
pub fn eval_var(
    vars: &Vars,
    name: &str,
    lens: &Lens,
    dark: bool,
    high_contrast: bool,
    current_color: &StyleValue,
    color_roles: &ColorRoles,
) -> Option<(NucRnVarValue, Option<String>)> {
    if !name.starts_with("--") {
        return None;
    }
    let Some(comps) = vars.get(name) else {
        // Check built-in platform ColorRole fallback (e.g. `--label`, `--background`).
        let role_name = name.strip_prefix("--")?;
        let role = ColorRole::from_name(role_name)?;
        let argb = color_roles.get(role, dark);
        let text = format_argb_hex(argb);
        let val = NucRnVarValue {
            kind: NUC_RN_VAR_COLOR,
            _pad: [0; 3],
            number: 0.0,
            color: argb,
            text_len: text.len() as u32,
        };
        return Some((val, Some(text)));
    };

    // 1. Try interpreting as a CSS color (supports hex, rgb, oklch, color-mix, light-dark, roles, currentcolor).
    if let (Some(argb), _) = resolve_components_as_color(
        comps,
        vars,
        current_color,
        dark,
        high_contrast,
        color_roles,
    ) {
        let text = format_argb_hex(argb);
        let val = NucRnVarValue {
            kind: NUC_RN_VAR_COLOR,
            _pad: [0; 3],
            number: 0.0,
            color: argb,
            text_len: text.len() as u32,
        };
        return Some((val, Some(text)));
    }

    // 2. Try interpreting as a CSS length (`px`, `rem`, `em`, `vw`, `vh`, `env()`, `calc()`),
    // parsed via `margin-top` so negative lengths (e.g. `-12px`) are accepted.
    let pending_len = [Decl::Pending {
        prop: StyleProp::MarginTop,
        from: "margin-top".to_owned(),
        value: comps.to_vec(),
    }];
    let res_len = resolve_with_dir(&pending_len, vars, dark, false);
    for d in res_len.decls.iter() {
        match d {
            Decl::MarginTop(schema::Dimension::Length(l)) => {
                let px = len(*l, lens);
                let text = format!("{px}px");
                return Some((
                    NucRnVarValue {
                        kind: NUC_RN_VAR_NUMBER,
                        _pad: [0; 3],
                        number: px,
                        color: 0,
                        text_len: text.len() as u32,
                    },
                    Some(text),
                ));
            }
            Decl::Calc(StyleProp::MarginTop, c) if !c.has_percent() => {
                let px = lens.eval(c);
                let text = format!("{px}px");
                return Some((
                    NucRnVarValue {
                        kind: NUC_RN_VAR_NUMBER,
                        _pad: [0; 3],
                        number: px,
                        color: 0,
                        text_len: text.len() as u32,
                    },
                    Some(text),
                ));
            }
            _ => {}
        }
    }

    // 3. Bare number.
    if let [Component::Number(n)] = comps {
        let text = Component::css_text(comps);
        return Some((
            NucRnVarValue {
                kind: NUC_RN_VAR_NUMBER,
                _pad: [0; 3],
                number: *n,
                color: 0,
                text_len: text.len() as u32,
            },
            Some(text),
        ));
    }

    // 4. Generic CSS text.
    let text = Component::css_text(comps);
    let val = NucRnVarValue {
        kind: NUC_RN_VAR_TEXT,
        _pad: [0; 3],
        number: 0.0,
        color: 0,
        text_len: text.len() as u32,
    };
    Some((val, Some(text)))
}

fn format_argb_hex(argb: u32) -> String {
    let a = (argb >> 24) & 0xFF;
    let r = (argb >> 16) & 0xFF;
    let g = (argb >> 8) & 0xFF;
    let b = argb & 0xFF;
    if a == 0xFF {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}

#[allow(clippy::too_many_arguments)]
fn compute_important_masks(
    sheet: &Sheet,
    important_rules: &[u32],
    placeholder_important: &[u32],
    kind: ComponentKind,
    vars: &Vars,
    used_dark: bool,
    rtl: bool,
    patch: &mut NucRnStylePatch,
) -> (u64, u64, u64, u64, u64) {
    let rules = &sheet.stylesheet().rules;
    let mut imp_l = 0u64;
    let mut imp_v = 0u64;
    let mut imp_t = 0u64;

    if !important_rules.is_empty() {
        let mut raw_decls: Vec<Decl> = Vec::new();
        let mut raw_groups: Vec<Group> = Vec::new();
        let mut has_important_glass_tint = false;
        for &ri in important_rules {
            let r = &rules[ri as usize];
            let g = group_of(r.layer);
            for d in &r.decls {
                if let Some(known) = d.known()
                    && known.is_known()
                {
                    let mut owned = known.clone();
                    if owned.prop().is_logical() {
                        owned = owned.resolve_logical(rtl);
                    }
                    raw_decls.push(owned);
                    raw_groups.push(g);
                }
            }
            if kind == ComponentKind::LiquidGlass {
                for c in &r.custom {
                    if c.name == "--glass-tint" {
                        has_important_glass_tint = true;
                    }
                }
            }
        }
        if has_important_glass_tint {
            imp_v |= NUC_RN_VISUAL_TINT_COLOR;
        }
        if !raw_decls.is_empty() {
            let rolled = rollback(&raw_decls, &raw_groups);
            let resolved = resolve_fabric(&rolled, vars, used_dark, rtl);
            for d in resolved.decls.iter() {
                if matches!(
                    d,
                    Decl::Pending { .. }
                        | Decl::Wide(
                            _,
                            CssWide::Unset | CssWide::Revert | CssWide::RevertLayer
                        )
                ) {
                    continue;
                }
                map_prop_to_important_bit(d.prop(), kind, &mut imp_l, &mut imp_v, &mut imp_t);
            }
        }
    }

    // Paint omits an empty shadow. An important none must still replace
    // an inline RN shadow. The zeroed patch clears color, offset and blur
    // until removal restores the native baseline via reset_text_mask.
    if kind.is_text_like() && imp_t & NUC_RN_TEXT_TEXT_SHADOW != 0
        && patch.present_text_mask & NUC_RN_TEXT_TEXT_SHADOW == 0
    {
        patch.text_shadow = NucRnTextShadow::default();
        patch.present_text_mask |= NUC_RN_TEXT_TEXT_SHADOW;
    }

    if kind == ComponentKind::TextInput && !placeholder_important.is_empty() {
        let mut ph_decls: Vec<Decl> = Vec::new();
        let mut ph_groups: Vec<Group> = Vec::new();
        for &ri in placeholder_important {
            let r = &rules[ri as usize];
            let g = group_of(r.layer);
            for d in &r.decls {
                if let Some(known) = d.known()
                    && known.is_known()
                {
                    ph_decls.push(known.clone());
                    ph_groups.push(g);
                }
            }
        }
        if !ph_decls.is_empty() {
            let ph_rolled = rollback(&ph_decls, &ph_groups);
            let ph_resolved = resolve_with_dir(&ph_rolled, vars, used_dark, rtl);
            if ph_resolved
                .decls
                .iter()
                .any(|d| matches!(d, Decl::Color(_)))
            {
                imp_t |= NUC_RN_TEXT_PLACEHOLDER_COLOR;
            }
        }
    }

    (
        imp_l & patch.present_layout_mask,
        imp_v & patch.present_visual_mask,
        imp_t & patch.present_text_mask,
        imp_l,
        imp_v,
    )
}

fn map_prop_to_important_bit(
    prop: StyleProp,
    kind: ComponentKind,
    imp_l: &mut u64,
    imp_v: &mut u64,
    imp_t: &mut u64,
) {
    match prop {
        // Layout
        StyleProp::Display => *imp_l |= NUC_RN_LAYOUT_DISPLAY,
        StyleProp::Position => *imp_l |= NUC_RN_LAYOUT_POSITION,
        StyleProp::FlexDirection => *imp_l |= NUC_RN_LAYOUT_FLEX_DIRECTION,
        StyleProp::FlexWrap => *imp_l |= NUC_RN_LAYOUT_FLEX_WRAP,
        StyleProp::JustifyContent => *imp_l |= NUC_RN_LAYOUT_JUSTIFY_CONTENT,
        StyleProp::AlignItems => *imp_l |= NUC_RN_LAYOUT_ALIGN_ITEMS,
        StyleProp::AlignSelf => *imp_l |= NUC_RN_LAYOUT_ALIGN_SELF,
        StyleProp::AlignContent => *imp_l |= NUC_RN_LAYOUT_ALIGN_CONTENT,
        StyleProp::FlexGrow => *imp_l |= NUC_RN_LAYOUT_FLEX_GROW,
        StyleProp::FlexShrink => *imp_l |= NUC_RN_LAYOUT_FLEX_SHRINK,
        StyleProp::FlexBasis => *imp_l |= NUC_RN_LAYOUT_FLEX_BASIS,
        StyleProp::RowGap => *imp_l |= NUC_RN_LAYOUT_ROW_GAP,
        StyleProp::ColumnGap => *imp_l |= NUC_RN_LAYOUT_COLUMN_GAP,
        StyleProp::Width => *imp_l |= NUC_RN_LAYOUT_WIDTH,
        StyleProp::Height => *imp_l |= NUC_RN_LAYOUT_HEIGHT,
        StyleProp::MinWidth => *imp_l |= NUC_RN_LAYOUT_MIN_WIDTH,
        StyleProp::MinHeight => *imp_l |= NUC_RN_LAYOUT_MIN_HEIGHT,
        StyleProp::MaxWidth => *imp_l |= NUC_RN_LAYOUT_MAX_WIDTH,
        StyleProp::MaxHeight => *imp_l |= NUC_RN_LAYOUT_MAX_HEIGHT,
        StyleProp::AspectRatio => *imp_l |= NUC_RN_LAYOUT_ASPECT_RATIO,
        StyleProp::PaddingTop => *imp_l |= NUC_RN_LAYOUT_PADDING_TOP,
        StyleProp::PaddingRight => *imp_l |= NUC_RN_LAYOUT_PADDING_RIGHT,
        StyleProp::PaddingBottom => *imp_l |= NUC_RN_LAYOUT_PADDING_BOTTOM,
        StyleProp::PaddingLeft => *imp_l |= NUC_RN_LAYOUT_PADDING_LEFT,
        StyleProp::MarginTop => *imp_l |= NUC_RN_LAYOUT_MARGIN_TOP,
        StyleProp::MarginRight => *imp_l |= NUC_RN_LAYOUT_MARGIN_RIGHT,
        StyleProp::MarginBottom => *imp_l |= NUC_RN_LAYOUT_MARGIN_BOTTOM,
        StyleProp::MarginLeft => *imp_l |= NUC_RN_LAYOUT_MARGIN_LEFT,
        StyleProp::Top => *imp_l |= NUC_RN_LAYOUT_TOP,
        StyleProp::Right => *imp_l |= NUC_RN_LAYOUT_RIGHT,
        StyleProp::Bottom => *imp_l |= NUC_RN_LAYOUT_BOTTOM,
        StyleProp::Left => *imp_l |= NUC_RN_LAYOUT_LEFT,
        StyleProp::OverflowX | StyleProp::OverflowY => *imp_l |= NUC_RN_LAYOUT_OVERFLOW,
        StyleProp::Direction => *imp_l |= NUC_RN_LAYOUT_DIRECTION,
        StyleProp::ZIndex => *imp_l |= NUC_RN_LAYOUT_Z_INDEX,
        StyleProp::BoxSizing => *imp_l |= NUC_RN_LAYOUT_BOX_SIZING,
        StyleProp::BorderTopWidth => *imp_l |= NUC_RN_LAYOUT_BORDER_TOP_WIDTH,
        StyleProp::BorderRightWidth => *imp_l |= NUC_RN_LAYOUT_BORDER_RIGHT_WIDTH,
        StyleProp::BorderBottomWidth => *imp_l |= NUC_RN_LAYOUT_BORDER_BOTTOM_WIDTH,
        StyleProp::BorderLeftWidth => *imp_l |= NUC_RN_LAYOUT_BORDER_LEFT_WIDTH,

        // Visual
        StyleProp::BackgroundColor => *imp_v |= NUC_RN_VISUAL_BACKGROUND_COLOR,
        StyleProp::BorderTopColor => *imp_v |= NUC_RN_VISUAL_BORDER_TOP_COLOR,
        StyleProp::BorderRightColor => *imp_v |= NUC_RN_VISUAL_BORDER_RIGHT_COLOR,
        StyleProp::BorderBottomColor => *imp_v |= NUC_RN_VISUAL_BORDER_BOTTOM_COLOR,
        StyleProp::BorderLeftColor => *imp_v |= NUC_RN_VISUAL_BORDER_LEFT_COLOR,
        StyleProp::BorderTopStyle
        | StyleProp::BorderRightStyle
        | StyleProp::BorderBottomStyle
        | StyleProp::BorderLeftStyle => *imp_v |= NUC_RN_VISUAL_BORDER_STYLE,
        StyleProp::BorderTopLeftRadius => *imp_v |= NUC_RN_VISUAL_BORDER_TOP_LEFT_RADIUS,
        StyleProp::BorderTopRightRadius => *imp_v |= NUC_RN_VISUAL_BORDER_TOP_RIGHT_RADIUS,
        StyleProp::BorderBottomRightRadius => *imp_v |= NUC_RN_VISUAL_BORDER_BOTTOM_RIGHT_RADIUS,
        StyleProp::BorderBottomLeftRadius => *imp_v |= NUC_RN_VISUAL_BORDER_BOTTOM_LEFT_RADIUS,
        StyleProp::Opacity => *imp_v |= NUC_RN_VISUAL_OPACITY,
        StyleProp::Transform
        | StyleProp::Translate
        | StyleProp::Rotate
        | StyleProp::Scale
        | StyleProp::Perspective => *imp_v |= NUC_RN_VISUAL_TRANSFORM,
        StyleProp::TransformOrigin => *imp_v |= NUC_RN_VISUAL_TRANSFORM_ORIGIN,
        StyleProp::BoxShadow => *imp_v |= NUC_RN_VISUAL_BOX_SHADOW,
        StyleProp::Filter => *imp_v |= NUC_RN_VISUAL_FILTER,
        StyleProp::PointerEvents => *imp_v |= NUC_RN_VISUAL_POINTER_EVENTS,
        StyleProp::BackfaceVisibility => *imp_v |= NUC_RN_VISUAL_BACKFACE_VISIBILITY,
        StyleProp::OutlineColor => *imp_v |= NUC_RN_VISUAL_OUTLINE_COLOR,
        StyleProp::OutlineWidth => *imp_v |= NUC_RN_VISUAL_OUTLINE_WIDTH,
        StyleProp::OutlineStyle => *imp_v |= NUC_RN_VISUAL_OUTLINE_STYLE,
        StyleProp::OutlineOffset => *imp_v |= NUC_RN_VISUAL_OUTLINE_OFFSET,
        StyleProp::AccentColor => {
            if kind.is_tint_target() {
                *imp_v |= NUC_RN_VISUAL_TINT_COLOR;
            }
        }
        StyleProp::ObjectFit => *imp_v |= NUC_RN_VISUAL_OBJECT_FIT,
        StyleProp::Visibility => *imp_v |= NUC_RN_VISUAL_VISIBILITY,
        StyleProp::MixBlendMode => *imp_v |= NUC_RN_VISUAL_MIX_BLEND_MODE,

        // Text / Inherited (own declaration on this node only)
        StyleProp::Color => *imp_t |= NUC_RN_TEXT_COLOR,
        StyleProp::FontFamily => *imp_t |= NUC_RN_TEXT_FONT_FAMILY,
        StyleProp::FontSize => *imp_t |= NUC_RN_TEXT_FONT_SIZE,
        StyleProp::FontWeight => *imp_t |= NUC_RN_TEXT_FONT_WEIGHT,
        StyleProp::FontStyle => *imp_t |= NUC_RN_TEXT_FONT_STYLE,
        StyleProp::LineHeight => *imp_t |= NUC_RN_TEXT_LINE_HEIGHT,
        StyleProp::LetterSpacing => *imp_t |= NUC_RN_TEXT_LETTER_SPACING,
        StyleProp::TextAlign => *imp_t |= NUC_RN_TEXT_TEXT_ALIGN,
        StyleProp::TextTransform => *imp_t |= NUC_RN_TEXT_TEXT_TRANSFORM,
        StyleProp::TextDecorationLine => *imp_t |= NUC_RN_TEXT_TEXT_DECORATION_LINE,
        StyleProp::TextDecorationColor => *imp_t |= NUC_RN_TEXT_TEXT_DECORATION_COLOR,
        StyleProp::TextDecorationStyle => *imp_t |= NUC_RN_TEXT_TEXT_DECORATION_STYLE,
        StyleProp::TextShadow => *imp_t |= NUC_RN_TEXT_TEXT_SHADOW,
        StyleProp::UserSelect => *imp_t |= NUC_RN_TEXT_USER_SELECT,
        StyleProp::LineClamp => *imp_t |= NUC_RN_TEXT_LINE_CLAMP,
        StyleProp::FontVariantCaps | StyleProp::FontVariantNumeric => {
            *imp_t |= NUC_RN_TEXT_FONT_VARIANT;
        }
        StyleProp::TextOverflow => *imp_t |= NUC_RN_TEXT_TEXT_OVERFLOW,
        StyleProp::TextWrapMode => *imp_t |= NUC_RN_TEXT_TEXT_WRAP_MODE,
        _ => {}
    }
}
