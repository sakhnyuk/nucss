//! What the compiler accepts but nucss doesn't apply: the reasons behind its warnings
//! (`Compiled::warnings`).
//!
//! The stylesheet stays valid CSS, so these are warnings, not errors: the declaration or the
//! rule is kept, and has no effect. Each entry is a fact about this repository's engine
//! (`crates/nucss-engine`, `crates/css-paint`) and its iOS painter
//! (`packages/nitro-ui/ios/Paint`: `CssPaint.swift` `ViewPaint.apply`, `TextStyle.swift`
//! `TextSpec.notDrawn`, `Effects.swift` `setFilter`, `Backgrounds.swift`). When one of them
//! learns to apply a property, its entry here goes.

use css_schema::filter::FilterFn;
use css_schema::{Style, StyleKind, StyleProp, TextDecorationStyle};

/// Why a longhand has no effect here, whatever its value; `None` when it may have one.
pub(crate) fn longhand(p: StyleProp) -> Option<&'static str> {
    use StyleProp as P;
    let p = p.to_physical(false);
    Some(match p.kind() {
        // Transitions and keyframe animations run (crates/css-motion, ios/Motion); see `value`
        // for a `transition-property` that names nothing that transitions yet and for an
        // animation on another timeline than the clock.
        StyleKind::Motion => match p {
            P::AnimationRangeStart
            | P::AnimationRangeEnd
            | P::ScrollTimelineName
            | P::ScrollTimelineAxis
            | P::ViewTimelineName
            | P::ViewTimelineAxis
            | P::ViewTimelineInset
            | P::TimelineScope => "nucss has no scroll-driven timelines yet",
            P::ViewTransitionName => "nucss has no view transitions",
            _ => return None,
        },
        _ => match p {
            // NitroUI's label lays its text out (it follows `text-wrap-mode: nowrap` and `text-overflow`).
            P::WhiteSpaceCollapse
            | P::TextWrapStyle
            | P::TabSize
            | P::WordSpacing
            | P::VerticalAlign
            | P::OverflowWrap => "a `Text` doesn't follow it yet",
            P::TextShadow
            | P::TextUnderlinePosition
            | P::BackdropFilter
            | P::TransformStyle
            | P::BackfaceVisibility
            | P::Isolation => "nucss doesn't draw it yet",
            // `pointer-events` is applied: a press passes a view with `none` (crates/nucss-engine/src/stacking.rs).
            P::Cursor => "nucss doesn't set a pointer's shape yet",
            P::UserSelect => "a `Text` can't be selected yet",
            // No control of the package takes a tint.
            P::AccentColor => "no element here has a control it would tint",
            P::ObjectPosition => "an `Image` doesn't follow it yet",
            // A `ScrollView` with a class scrolls, but not with these yet.
            P::OverscrollBehaviorX
            | P::OverscrollBehaviorY
            | P::ScrollSnapType
            | P::ScrollSnapAlign
            | P::ScrollSnapStop
            | P::ScrollPaddingTop
            | P::ScrollPaddingRight
            | P::ScrollPaddingBottom
            | P::ScrollPaddingLeft
            | P::ScrollMarginTop
            | P::ScrollMarginRight
            | P::ScrollMarginBottom
            | P::ScrollMarginLeft => "a `ScrollView` doesn't follow it yet",
            _ => return None,
        },
    })
}

/// Why a declaration of `longhands` has no effect: every longhand it sets has none (a
/// shorthand such as `text-decoration` sets some that do, and is not reported).
pub(crate) fn declaration(longhands: &[StyleProp]) -> Option<&'static str> {
    let first = longhand(*longhands.first()?)?;
    longhands
        .iter()
        .all(|p| longhand(*p).is_some())
        .then_some(first)
}

/// What of a value isn't drawn yet, when the property is: `filter: blur()`,
/// `background-clip: text`, a wavy line.
pub(crate) fn value(style: &Style) -> Option<String> {
    use css_schema::background::BgBox;
    match style {
        Style::AnimationTimeline(list) => list
            .iter()
            .any(|t| *t != css_schema::AnimationTimeline::Auto)
            .then(|| {
                "an animation on a scroll or view timeline (or on none) doesn't run: \
                 nucss has no scroll-driven timelines yet"
                    .to_owned()
            }),
        // Layout properties transition by a layout at every frame, as CSS means them; the frame
        // as a transition target of its own does nothing here.
        Style::TransitionProperty(targets) => targets
            .contains(&css_schema::TransitionTarget::Prop(StyleProp::Frame))
            .then(|| {
                "`-nuc-frame` isn't a transition target here: a layout property transitions \
                 itself (`transition: width 300ms`)"
                    .to_owned()
            }),
        Style::Filters(StyleProp::Filter, list) => {
            let other = list.iter().find_map(|f| match f {
                FilterFn::Opacity(_) | FilterFn::DropShadow { .. } => None,
                FilterFn::Blur(_) => Some("blur"),
                FilterFn::Brightness(_) => Some("brightness"),
                FilterFn::Contrast(_) => Some("contrast"),
                FilterFn::Grayscale(_) => Some("grayscale"),
                FilterFn::HueRotate(_) => Some("hue-rotate"),
                FilterFn::Invert(_) => Some("invert"),
                FilterFn::Saturate(_) => Some("saturate"),
                FilterFn::Sepia(_) => Some("sepia"),
                FilterFn::Material(..) => Some("-nuc-material"),
            });
            if let Some(f) = other {
                return Some(format!(
                    "`filter: {f}()` isn't drawn yet: nucss draws `opacity()` and \
                     `drop-shadow()`"
                ));
            }
            let shadows = list
                .iter()
                .filter(|f| matches!(f, FilterFn::DropShadow { .. }))
                .count();
            (shadows > 1)
                .then(|| "only the last `drop-shadow()` of a `filter` is drawn yet".to_owned())
        }
        Style::BackgroundClip(boxes) => boxes
            .contains(&BgBox::Text)
            .then(|| "`background-clip: text` isn't drawn yet: the layer draws nothing".to_owned()),
        Style::ObjectFit(css_schema::ObjectFit::ScaleDown) => Some(
            "`object-fit: scale-down` is drawn as `contain` yet: a picture smaller than its box \
             is scaled up"
                .to_owned(),
        ),
        // Laid out as `relative` without insets (`css_values::layout_style`); nothing follows a
        // scroll offset, which is NitroUI's scroll view's own.
        Style::Position(css_schema::Position::Sticky) => Some(
            "`position: sticky` doesn't stick yet: the box stays in flow where it is laid out, \
             and its `top` / `right` / `bottom` / `left` do nothing"
                .to_owned(),
        ),
        Style::TextDecorationStyle(TextDecorationStyle::Wavy) => {
            Some("a wavy line isn't drawn yet".to_owned())
        }
        // `css_values::style::limit`: Taffy 0.16 takes the intrinsic size keywords in sizes only;
        // `stretch` is an expression of the containing block there (`stretch_limits`). Chrome 158
        // takes them in both axes (a `min-height: min-content` is the content's height).
        Style::MinWidth(d) | Style::MinHeight(d) | Style::MaxWidth(d) | Style::MaxHeight(d)
            if d.is_sizing_keyword() && *d != css_schema::Dimension::Stretch =>
        {
            let k = match d {
                css_schema::Dimension::MinContent => "min-content",
                css_schema::Dimension::MaxContent => "max-content",
                _ => "fit-content",
            };
            Some(limit_keyword(style.prop(), k))
        }
        Style::FitContentCalc(
            p @ (StyleProp::MinWidth
            | StyleProp::MinHeight
            | StyleProp::MaxWidth
            | StyleProp::MaxHeight),
            _,
        ) => Some(limit_keyword(*p, "fit-content()")),
        _ => None,
    }
}

/// The warning of an intrinsic size keyword in a smallest or largest size.
fn limit_keyword(p: StyleProp, k: &str) -> String {
    let p = p.name().unwrap_or("?");
    let none = if p.starts_with("max") { "none" } else { "auto" };
    format!(
        "`{p}: {k}` has no effect yet: the layout engine (Taffy 0.16) takes `min-content`, \
         `max-content` and `fit-content` in `width`, `height` and `flex-basis` only, so here it is \
         `{none}`"
    )
}

#[cfg(test)]
mod tests {
    use css_schema::catalog::styles;
    use css_schema::{StyleKind, StyleProp};

    /// Longhands of kind `Layout` that layout reads nothing from and no painter is sent: the engine's
    /// `css_values::style::apply` arms that do nothing for them, and that nothing else of the engine reads.
    /// (`z-index` orders a parent's views: `crates/nucss-engine/src/stacking.rs`.)
    const NOT_LAID_OUT: &[StyleProp] = &[];

    /// Whether some part of the engine takes the longhand: layout, a painter (a style set the engine sends it in), or
    /// motion.
    fn taken(p: StyleProp) -> bool {
        let p = p.to_physical(false);
        let painted = [styles::TEXT, styles::TEXT_FIELD, styles::IMAGE, styles::BOX, styles::SCROLL, styles::TEXT_FIELD_CUSTOM]
            .iter()
            .any(|set| set.contains(&p));
        match p.kind() {
            StyleKind::Layout => !NOT_LAID_OUT.contains(&p) || painted,
            // Inputs of a value the painters get (the background's and the mask's layers, the transform's box).
            StyleKind::Motion | StyleKind::Transition | StyleKind::Paint => true,
            _ => painted,
        }
    }

    /// Every longhand the compiler keeps either reaches something that applies it or is warned about: CSS that
    /// compiles and does nothing says so (the rule "valid CSS we don't support = a warning"). When a property starts
    /// to be applied, its entry in `longhand` goes; this test then says which.
    #[test]
    fn every_longhand_is_applied_or_warned() {
        let silent: Vec<&str> = StyleProp::ALL
            .iter()
            .filter(|p| !taken(**p) && super::longhand(**p).is_none())
            .filter_map(|p| p.name())
            .collect();
        assert!(silent.is_empty(), "compiled, applied nowhere, no warning: {silent:?}");
        assert!(super::longhand(StyleProp::ZIndex).is_none());
    }
}
