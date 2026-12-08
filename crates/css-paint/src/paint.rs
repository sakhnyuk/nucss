//! What a node's paint needs its boxes for, in one appearance. Lengths go through `css-values`
//! (`crate::style::len`).
//!
//! Backgrounds (CSS Backgrounds 3, CSS Images 3 and 4): the layers of
//! `background-image` resolved after layout into the `Layers` the host draws —
//! each tile sized, positioned and repeated in its box, each gradient's line, ellipse or center
//! placed in its tile, its stops fixed up and its hints expanded — like the used radii
//!.

use std::sync::Arc;

use css_schema::{
    self as schema, BgAttachment, BgBox, BgRepeat, BgSize, BlendMode, Dimension, Gradient,
    GradientKind, Image, ImageInfo, LengthPercentage, LinearDir, PositionAxis, RadialSize,
    StopItem, StopPos, Style as Decl,
};

use crate::style::{Units, len};
use crate::value::{ColorSet, ColorValue, HostColor, Layer, LayerImage, Stop, StyleValue};

/// The boxes of a laid out node: its border box's size, its used border widths and padding
/// (top, right, bottom, left) in pt, and the display's scale (for `image-set()`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geom {
    pub size: (f32, f32),
    pub border: [f32; 4],
    pub padding: [f32; 4],
    /// The used margins, for a `clip-path` of the margin box.
    pub margin: [f32; 4],
    /// Whether its `overflow` clips (`hidden` or `scroll` on an axis): `preserve-3d` is
    /// `flat` then.
    pub clips: bool,
    pub scale: f32,
}

/// What resolving layers needs besides the declarations: the node's boxes and the
/// stylesheet's images.
/// `images` is the stylesheet's image table (`css_schema::StyleSheet::images`): a layer's
/// `Image { index }` is an index into it.
#[derive(Clone, Copy, Debug)]
pub struct Paint<'a> {
    pub geom: Geom,
    pub images: &'a [ImageInfo],
}

/// A node's last declaration of each background longhand.
#[derive(Default)]
pub(crate) struct Background<'a> {
    pub image: Option<&'a [Image]>,
    size: Option<&'a [BgSize]>,
    x: Option<&'a [PositionAxis]>,
    y: Option<&'a [PositionAxis]>,
    repeat: Option<&'a [(BgRepeat, BgRepeat)]>,
    origin: Option<&'a [BgBox]>,
    clip: Option<&'a [BgBox]>,
    blend: Option<&'a [BlendMode]>,
    attachment: Option<&'a [BgAttachment]>,
    /// A mask's: its positions as pairs, its modes and compositing operators; its
    /// boxes start at the border box.
    mask: bool,
    position: Option<&'a [schema::BgPosition]>,
    mode: Option<&'a [schema::MaskMode]>,
    composite: Option<&'a [schema::MaskComposite]>,
}

impl<'a> Background<'a> {
    /// Takes `d` if it is a background longhand; a CSS-wide keyword puts its initial value
    /// back (none of them inherits; `inherit` came substituted, `Surface::inherit_wide`).
    pub(crate) fn take(&mut self, d: &'a Decl) -> bool {
        use schema::StyleProp as P;
        match d {
            Decl::BackgroundImage(v) => self.image = Some(v),
            Decl::BackgroundSize(v) => self.size = Some(v),
            Decl::BackgroundPositionX(v) => self.x = Some(v),
            Decl::BackgroundPositionY(v) => self.y = Some(v),
            Decl::BackgroundRepeat(v) => self.repeat = Some(v),
            Decl::BackgroundOrigin(v) => self.origin = Some(v),
            Decl::BackgroundClip(v) => self.clip = Some(v),
            Decl::BackgroundBlendMode(v) => self.blend = Some(v),
            Decl::BackgroundAttachment(v) => self.attachment = Some(v),
            Decl::Wide(p, _) => match p {
                P::BackgroundImage => self.image = None,
                P::BackgroundSize => self.size = None,
                P::BackgroundPositionX => self.x = None,
                P::BackgroundPositionY => self.y = None,
                P::BackgroundRepeat => self.repeat = None,
                P::BackgroundOrigin => self.origin = None,
                P::BackgroundClip => self.clip = None,
                P::BackgroundBlendMode => self.blend = None,
                P::BackgroundAttachment => self.attachment = None,
                _ => return false,
            },
            _ => return false,
        }
        true
    }

    /// Takes `d` if it is a mask longhand, as [`take`](Self::take) does a background's.
    pub(crate) fn take_mask(&mut self, d: &'a Decl) -> bool {
        use schema::StyleProp as P;
        self.mask = true;
        match d {
            Decl::MaskImage(v) => self.image = Some(v),
            Decl::MaskSize(v) => self.size = Some(v),
            Decl::MaskPosition(v) => self.position = Some(v),
            Decl::MaskRepeat(v) => self.repeat = Some(v),
            Decl::MaskOrigin(v) => self.origin = Some(v),
            Decl::MaskClip(v) => self.clip = Some(v),
            Decl::MaskMode(v) => self.mode = Some(v),
            Decl::MaskComposite(v) => self.composite = Some(v),
            Decl::Wide(p, _) => match p {
                P::MaskImage => self.image = None,
                P::MaskSize => self.size = None,
                P::MaskPosition => self.position = None,
                P::MaskRepeat => self.repeat = None,
                P::MaskOrigin => self.origin = None,
                P::MaskClip => self.clip = None,
                P::MaskMode => self.mode = None,
                P::MaskComposite => self.composite = None,
                _ => return false,
            },
            _ => return false,
        }
        true
    }

    /// The number of layers: `background-image`'s list decides (CSS Backgrounds 3 §2.1).
    fn count(&self) -> usize {
        self.image.map_or(1, <[Image]>::len)
    }

    /// The clip of the last layer: what `background-color` paints into.
    pub(crate) fn color_clip(&self) -> BgBox {
        nth(self.clip, self.count() - 1, BgBox::BorderBox)
    }

    /// Whether any layer draws something.
    pub(crate) fn has_images(&self) -> bool {
        self.image
            .is_some_and(|v| v.iter().any(|i| !matches!(i, Image::None)))
    }
}

/// A mask layer of `mask-mode: luminance` (CSS Masking 1 §7.1): a gradient whose stops are
/// all literal colors becomes black at the alpha of each stop's luminance — the mask's
/// coverage — and `alpha`; otherwise it keeps `luminance` for the host.
fn luminance_to_alpha(l: &mut Layer) {
    let lit = |c: &ColorValue| match c {
        ColorValue::Color(HostColor::Rgba { r, g, b, a }) => Some((*r, *g, *b, *a)),
        _ => None,
    };
    if !matches!(l.image, LayerImage::Image { .. })
        && l.stops.iter().all(|s| lit(&s.color).is_some())
    {
        for s in &mut l.stops {
            let Some((r, g, b, a)) = lit(&s.color) else {
                continue;
            };
            // Rec. 709 luminance of the sRGB values, as CSS Masking's `luminance`.
            let y = 0.2125 * f32::from(r) + 0.7154 * f32::from(g) + 0.0721 * f32::from(b);
            let alpha = (y / 255.0) * f32::from(a);
            s.color = ColorValue::Color(HostColor::Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: alpha.round().clamp(0.0, 255.0) as u8,
            });
        }
        l.mode = 0;
    } else {
        l.mode = 1;
    }
}

/// Item `i` of a list that repeats to the number of layers.
fn nth<T: Copy>(list: Option<&[T]>, i: usize, initial: T) -> T {
    match list {
        Some(v) if !v.is_empty() => v[i % v.len()],
        _ => initial,
    }
}

/// A rectangle: `x y w h`.
#[derive(Clone, Copy, Debug)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    fn inset(self, e: [f32; 4]) -> Rect {
        Rect {
            x: self.x + e[3],
            y: self.y + e[0],
            w: (self.w - e[1] - e[3]).max(0.0),
            h: (self.h - e[0] - e[2]).max(0.0),
        }
    }
}

fn area(g: &Geom, b: BgBox) -> Rect {
    let border = Rect {
        x: 0.0,
        y: 0.0,
        w: g.size.0.max(0.0),
        h: g.size.1.max(0.0),
    };
    match b {
        BgBox::PaddingBox | BgBox::Text => border.inset(g.border),
        BgBox::ContentBox => border.inset(g.border).inset(g.padding),
        _ => border,
    }
}

/// Clean numbers: a layer is not sent again for a difference in the last bits.
fn clean(v: f32) -> f32 {
    if v.is_finite() {
        (v * 1024.0).round() / 1024.0
    } else {
        0.0
    }
}

fn lp(v: LengthPercentage, of: f32, units: Units) -> f32 {
    match v {
        LengthPercentage::Length(l) => len(l, units),
        LengthPercentage::Percent(p) => of * p / 100.0,
    }
}

/// An offset along one axis of an area of `room` (the area less the tile): a percentage is of
/// the room, as CSS aligns the tile's point with the area's (CSS Backgrounds 3 §3.6).
fn offset(a: PositionAxis, room: f32, units: Units) -> f32 {
    let v = lp(a.offset, room, units);
    if a.from_end { room - v } else { v }
}

/// A point in a box of `w × h` (a gradient's center): percentages of the box.
fn point(at: schema::BgPosition, w: f32, h: f32, units: Units) -> (f32, f32) {
    (offset(at.x, w, units), offset(at.y, h, units))
}

/// The image of a layer: its index in the stylesheet's table, its size in pt and its ratio (0 for
/// what it doesn't have).
fn file(image: &Image, paint: &Paint<'_>) -> Option<(u32, f32, f32, f32)> {
    let find = |path: &str, scale: f32| {
        // Exact match wins; otherwise a unique `/<path>` suffix match (a reactive value names the
        // file as the stylesheet wrote it) without allocating.
        let mut suffix_hit: Option<usize> = None;
        let mut ambiguous = false;
        for (k, i) in paint.images.iter().enumerate() {
            if i.scale != scale {
                continue;
            }
            if i.path == path {
                return Some(k);
            }
            if !ambiguous
                && i.path.len() > path.len()
                && i.path.as_bytes()[i.path.len() - path.len() - 1] == b'/'
                && i.path.ends_with(path)
            {
                if suffix_hit.is_some() {
                    ambiguous = true;
                } else {
                    suffix_hit = Some(k);
                }
            }
        }
        (!ambiguous).then_some(suffix_hit).flatten()
    };
    let (path, scale) = match image {
        Image::Url(p) => (p.as_str(), 1.0),
        // The smallest resolution at least the display's, else the largest (CSS Images 4 §2.2).
        Image::Set(c) => {
            let s = paint.geom.scale.max(1.0);
            let pick = c
                .iter()
                .filter(|(_, x)| *x >= s)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .or_else(|| c.iter().max_by(|a, b| a.1.total_cmp(&b.1)))?;
            (pick.0.as_str(), pick.1)
        }
        _ => return None,
    };
    let i = find(path, scale)?;
    let info = &paint.images[i];
    Some((u32::try_from(i).ok()?, info.width, info.height, info.ratio))
}

/// The resolved layers of a node, the first on top: `None` for no layer that draws. `current`
/// is the node's computed `color`, `text` whether the node is a text (`background-clip: text`
/// draws only into a text's glyphs). `color` is a `background-color` that paints
/// under the layers into a box other than the border box (the last layer's clip): it becomes
/// the bottom layer, a gradient of one color.
pub(crate) fn layers(
    bg: &Background<'_>,
    units: Units,
    paint: &Paint<'_>,
    current: &StyleValue,
    text: bool,
    color: Option<ColorValue>,
) -> Option<Vec<Layer>> {
    let g = &paint.geom;
    let n = bg.count();
    let mut out = Vec::with_capacity((n + 1).min(crate::value::MAX_LIST));
    for i in 0..n {
        let Some(image) = bg.image.and_then(|v| v.get(i)) else {
            continue;
        };
        if matches!(image, Image::None) {
            continue;
        }
        let clip = nth(bg.clip, i, BgBox::BorderBox);
        if clip == BgBox::Text && !text {
            continue;
        }
        // A mask's boxes start at the border box (CSS Masking 1); `no-clip` paints anywhere.
        let initial_origin = if bg.mask {
            BgBox::BorderBox
        } else {
            BgBox::PaddingBox
        };
        // A native view has no viewport to fix a background to: `fixed` is `scroll`, as on
        // iOS Safari; `local` is `scroll` too (SCOPE).
        let _ = nth(bg.attachment, i, BgAttachment::Scroll);
        let origin = nth(bg.origin, i, initial_origin);
        let a = area(g, origin);
        let intrinsic = match image {
            Image::Gradient(_) => None,
            _ => match file(image, paint) {
                Some(f) => Some(f),
                None => continue,
            },
        };
        let (rx, ry) = nth(bg.repeat, i, (BgRepeat::Repeat, BgRepeat::Repeat));
        let size = nth(bg.size, i, BgSize::AUTO);
        let Some((mut tw, mut th)) = tile_size(size, a, intrinsic.map(|f| (f.1, f.2, f.3)), units)
        else {
            continue;
        };
        // `round`: a whole number of tiles; an `auto` other axis keeps the ratio.
        let auto = |d: usize| match size {
            BgSize::Explicit(w, h) => matches!(if d == 0 { w } else { h }, Dimension::Auto),
            _ => false,
        };
        let rounded = |side: f32, t: f32| {
            let k = (side / t).round().max(1.0);
            side / k
        };
        let (ow, oh) = (tw, th);
        if rx == BgRepeat::Round && tw > 0.0 {
            tw = rounded(a.w, tw);
        }
        if ry == BgRepeat::Round && th > 0.0 {
            th = rounded(a.h, th);
        }
        if rx == BgRepeat::Round && ry != BgRepeat::Round && auto(1) && ow > 0.0 {
            th = oh * tw / ow;
        }
        if ry == BgRepeat::Round && rx != BgRepeat::Round && auto(0) && oh > 0.0 {
            tw = ow * th / oh;
        }
        if !(tw > 0.0 && th > 0.0) {
            continue;
        }
        let (px, py) = match bg.position {
            Some(v) if !v.is_empty() => (v[i % v.len()].x, v[i % v.len()].y),
            _ => (
                nth(bg.x, i, PositionAxis::START),
                nth(bg.y, i, PositionAxis::START),
            ),
        };
        let axis = |r: BgRepeat, side: f32, t: f32, at: PositionAxis, start: f32| {
            // `space`: as many whole tiles as fit, the space shared between them; with fewer
            // than two the tile is placed as `no-repeat`.
            if r == BgRepeat::Space {
                let k = (side / t).floor();
                if k >= 2.0 {
                    return (start, (side - k * t) / (k - 1.0), Layer::REPEAT);
                }
                return (start + offset(at, side - t, units), 0.0, Layer::NO_REPEAT);
            }
            let flag = if r == BgRepeat::NoRepeat {
                Layer::NO_REPEAT
            } else {
                Layer::REPEAT
            };
            (start + offset(at, side - t, units), 0.0, flag)
        };
        let (x, sx, fx) = axis(rx, a.w, tw, px, a.x);
        let (y, sy, fy) = axis(ry, a.h, th, py, a.y);
        let (image, repeating, space, hue, stops) = match (image, intrinsic) {
            (Image::Gradient(gr), _) => {
                let (img, line) = geometry(gr, tw, th, units);
                let stops = stops(gr, line, units, current);
                let (repeating, stops) = repeat_span(gr, stops);
                (img, repeating, gr.space, gr.hue, stops)
            }
            (_, Some((index, ..))) => (
                LayerImage::Image { index },
                false,
                schema::ColorSpace::Srgb,
                schema::HueMethod::Shorter,
                Vec::new(),
            ),
            _ => continue,
        };
        out.push(Layer {
            image,
            repeating,
            tile: [clean(x), clean(y), clean(tw), clean(th)],
            spacing: [clean(sx), clean(sy)],
            repeat: [fx, fy],
            clip: clip_code(clip),
            blend: u8::try_from(nth(bg.blend, i, BlendMode::Normal).code()).unwrap_or(0),
            mode: 0,
            composite: nth(bg.composite, i, schema::MaskComposite::Add).code(),
            space,
            hue,
            stops,
        });
        // `luminance` (an image's `match-source` is `alpha`): a gradient of literal colors
        // becomes the alpha of their luminance here; the host does it for the rest.
        if bg.mask
            && nth(bg.mode, i, schema::MaskMode::MatchSource) == schema::MaskMode::Luminance
            && let Some(l) = out.last_mut()
        {
            luminance_to_alpha(l);
        }
    }
    if let Some(c) = color
        && out.len() < crate::value::MAX_LIST
    {
        let clip = bg.color_clip();
        if clip != BgBox::Text || text {
            let r = area(
                g,
                if clip == BgBox::Text {
                    BgBox::BorderBox
                } else {
                    clip
                },
            );
            out.push(Layer {
                image: LayerImage::Linear {
                    x1: 0.0,
                    y1: 0.0,
                    x2: 0.0,
                    y2: clean(r.h),
                },
                repeating: false,
                tile: [clean(r.x), clean(r.y), clean(r.w), clean(r.h)],
                spacing: [0.0, 0.0],
                repeat: [Layer::NO_REPEAT, Layer::NO_REPEAT],
                clip: clip_code(clip),
                blend: 0,
                mode: 0,
                composite: 0,
                space: schema::ColorSpace::Srgb,
                hue: schema::HueMethod::Shorter,
                stops: vec![
                    Stop {
                        position: 0.0,
                        color: c.clone(),
                    },
                    Stop {
                        position: 1.0,
                        color: c,
                    },
                ],
            });
        }
    }
    out.truncate(crate::value::MAX_LIST);
    (!out.is_empty()).then_some(out)
}

fn clip_code(b: BgBox) -> u8 {
    match b {
        BgBox::PaddingBox => Layer::CLIP_PADDING,
        BgBox::ContentBox => Layer::CLIP_CONTENT,
        BgBox::Text => Layer::CLIP_TEXT,
        // A native view's drawing area is its border box, so `mask-clip: no-clip` maps to
        // `CLIP_BORDER`.
        BgBox::NoClip => Layer::CLIP_BORDER,
        _ => Layer::CLIP_BORDER,
    }
}

/// The size of a tile in an area (CSS Backgrounds 3 §3.9, CSS Images 3 §5.3's default sizing):
/// `intrinsic` is an image's width, height and ratio, 0 for what it doesn't have (an SVG with
/// only a `viewBox` has a ratio; one with neither is sized as a gradient); a gradient has none.
/// `None` when the tile is empty.
fn tile_size(
    size: BgSize,
    a: Rect,
    intrinsic: Option<(f32, f32, f32)>,
    units: Units,
) -> Option<(f32, f32)> {
    let (iw, ih, own) = intrinsic.unwrap_or((0.0, 0.0, 0.0));
    let (iw, ih) = ((iw > 0.0).then_some(iw), (ih > 0.0).then_some(ih));
    let ratio = match (iw, ih) {
        (Some(w), Some(h)) => Some(w / h),
        _ => (own > 0.0).then_some(own),
    };
    let contain = |r: f32| {
        if a.w / a.h.max(f32::MIN_POSITIVE) > r {
            (a.h * r, a.h)
        } else {
            (a.w, a.w / r)
        }
    };
    let (w, h) = match (size, ratio) {
        (BgSize::Cover | BgSize::Contain, None) => (a.w, a.h),
        (BgSize::Cover, Some(r)) => {
            if a.w / a.h.max(f32::MIN_POSITIVE) > r {
                (a.w, a.w / r)
            } else {
                (a.h * r, a.h)
            }
        }
        (BgSize::Contain, Some(r)) => contain(r),
        (BgSize::Explicit(dw, dh), _) => {
            let res = |d: Dimension, of: f32| match d {
                Dimension::Length(l) => Some(len(l, units).max(0.0)),
                Dimension::Percent(p) => Some((of * p / 100.0).max(0.0)),
                // `auto`; a sizing keyword is no `background-size` (`Style::is_known`).
                _ => None,
            };
            match (res(dw, a.w), res(dh, a.h)) {
                (Some(w), Some(h)) => (w, h),
                (None, None) => match (iw, ih, ratio) {
                    (Some(w), Some(h), _) => (w, h),
                    // One size and a ratio give the other; a ratio alone is `contain`.
                    (Some(w), None, Some(r)) => (w, w / r),
                    (None, Some(h), Some(r)) => (h * r, h),
                    (None, None, Some(r)) => contain(r),
                    (Some(w), None, None) => (w, a.h),
                    (None, Some(h), None) => (a.w, h),
                    (None, None, None) => (a.w, a.h),
                },
                (Some(w), None) => match (ratio, ih) {
                    (Some(r), _) => (w, w / r),
                    (None, Some(h)) => (w, h),
                    (None, None) => (w, a.h),
                },
                (None, Some(h)) => match (ratio, iw) {
                    (Some(r), _) => (h * r, h),
                    (None, Some(w)) => (w, h),
                    (None, None) => (a.w, h),
                },
            }
        }
    };
    (w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0).then_some((w, h))
}

/// A gradient's geometry in a tile of `w × h`, and the length its length stops are against.
fn geometry(g: &Gradient, w: f32, h: f32, units: Units) -> (LayerImage, f32) {
    match &g.kind {
        GradientKind::Linear(dir) => {
            let deg = match *dir {
                LinearDir::Angle(a) => a,
                // The angle whose perpendicular through the center meets the two other
                // corners (CSS Images 3 §3.1.1).
                LinearDir::Corner { x, y } => {
                    (f32::from(x) * h).atan2(-f32::from(y) * w).to_degrees()
                }
            };
            let t = deg.to_radians();
            let (dx, dy) = (t.sin(), -t.cos());
            let length = (w * t.sin()).abs() + (h * t.cos()).abs();
            let (cx, cy) = (w / 2.0, h / 2.0);
            let half = length / 2.0;
            (
                LayerImage::Linear {
                    x1: clean(cx - dx * half),
                    y1: clean(cy - dy * half),
                    x2: clean(cx + dx * half),
                    y2: clean(cy + dy * half),
                },
                length,
            )
        }
        GradientKind::Radial { circle, size, at } => {
            let (cx, cy) = point(*at, w, h, units);
            let (sx, sy) = (cx.abs().min((w - cx).abs()), cy.abs().min((h - cy).abs()));
            let (fx, fy) = (cx.abs().max((w - cx).abs()), cy.abs().max((h - cy).abs()));
            let (mut rx, mut ry) = match *size {
                RadialSize::Circle(l) => {
                    let r = len(l, units).max(0.0);
                    (r, r)
                }
                RadialSize::Ellipse(a, b) => (lp(a, w, units).max(0.0), lp(b, h, units).max(0.0)),
                RadialSize::ClosestSide if *circle => (sx.min(sy), sx.min(sy)),
                RadialSize::FarthestSide if *circle => (fx.max(fy), fx.max(fy)),
                RadialSize::ClosestSide => (sx, sy),
                RadialSize::FarthestSide => (fx, fy),
                RadialSize::ClosestCorner | RadialSize::FarthestCorner => {
                    let (dx, dy) = if matches!(size, RadialSize::ClosestCorner) {
                        (sx, sy)
                    } else {
                        (fx, fy)
                    };
                    if *circle {
                        let r = dx.hypot(dy);
                        (r, r)
                    } else if dx > 0.0 && dy > 0.0 {
                        // The ellipse through the corner with the sides' aspect ratio.
                        (dx * std::f32::consts::SQRT_2, dy * std::f32::consts::SQRT_2)
                    } else {
                        (dx, dy)
                    }
                }
            };
            // A degenerate ellipse is drawn as a very thin one (CSS Images 3 §3.2.2).
            let tiny = 1.0 / 1024.0;
            if rx <= 0.0 || ry <= 0.0 {
                if rx <= 0.0 && ry <= 0.0 {
                    (rx, ry) = (tiny, tiny);
                } else if rx <= 0.0 {
                    rx = tiny;
                } else {
                    ry = tiny;
                }
            }
            (
                LayerImage::Radial {
                    cx: clean(cx),
                    cy: clean(cy),
                    rx: clean(rx).max(tiny),
                    ry: clean(ry).max(tiny),
                },
                rx,
            )
        }
        GradientKind::Conic { from, at } => {
            let (cx, cy) = point(*at, w, h, units);
            (
                LayerImage::Conic {
                    cx: clean(cx),
                    cy: clean(cy),
                    from: *from,
                },
                360.0,
            )
        }
    }
}

pub(crate) fn color_value(v: StyleValue) -> ColorValue {
    match v {
        StyleValue::ColorSet(s) => ColorValue::Set(s),
        v => ColorValue::Color(v.as_color().unwrap_or(HostColor::Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 0,
        })),
    }
}

/// `b` mixed into `a` by `share`, entry by entry for colors per appearance.
fn mix_values(g: &Gradient, a: &ColorValue, b: &ColorValue, share: f32) -> ColorValue {
    fn at(v: &ColorValue, i: usize) -> &HostColor {
        match v {
            ColorValue::Color(c) => c,
            ColorValue::Set(s) => &s.0[i],
        }
    }
    match (a, b) {
        (ColorValue::Color(x), ColorValue::Color(y)) => {
            ColorValue::Color(crate::colors::mix(g.space, g.hue, x, y, share))
        }
        _ => {
            let colors: [HostColor; crate::value::APPEARANCES] = std::array::from_fn(|i| {
                crate::colors::mix(g.space, g.hue, at(a, i), at(b, i), share)
            });
            if colors[1..].iter().all(|c| *c == colors[0]) {
                let [first, ..] = colors;
                ColorValue::Color(first)
            } else {
                ColorValue::Set(ColorSet::new(colors))
            }
        }
    }
}

/// How many stops a color hint becomes: the curve between two colors, drawn in straight pieces.
const HINT_STEPS: usize = 10;

/// The stops of a gradient on its line (CSS Images 3 §3.5.3): positions as fractions of
/// `line` (a length stop) or of the turn (an angle), the fix-up done, hints expanded.
fn stops(g: &Gradient, line: f32, units: Units, current: &StyleValue) -> Vec<Stop> {
    let frac = |p: StopPos| match p {
        StopPos::Percent(v) => v / 100.0,
        StopPos::Length(l) if line > 0.0 => len(l, units) / line,
        StopPos::Length(_) => 0.0,
        StopPos::Angle(a) => a / 360.0,
    };
    let last_color = g
        .stops
        .iter()
        .rposition(|s| matches!(s, StopItem::Color { .. }));
    let mut out: Vec<Stop> = Vec::with_capacity(g.stops.len());
    // Deferred hints `(left_color_index_in_out, clamped_position)`: empty (no allocation) for the
    // common case of gradients without hints.
    let mut hints: Vec<(usize, f32)> = Vec::new();
    let mut max = f32::NEG_INFINITY;
    let mut seen_color = false;
    let mut run_start: Option<usize> = None;

    for (idx, item) in g.stops.iter().enumerate() {
        match item {
            StopItem::Color { color, at } => {
                // 1. The first and the last color stops are at 0 and 1 when they don't say.
                let pos = at.map(frac).or_else(|| {
                    if !seen_color {
                        Some(0.0)
                    } else if Some(idx) == last_color {
                        Some(1.0)
                    } else {
                        None
                    }
                });
                seen_color = true;
                let color = color_value(crate::colors::resolve(color, current));
                if let Some(mut p) = pos {
                    // 2. No position before a larger one.
                    if p < max {
                        p = max;
                    }
                    max = max.max(p);
                    let end = out.len();
                    out.push(Stop { position: p, color });
                    // 3. A run of color stops without positions spreads evenly between its neighbors.
                    if let Some(start) = run_start.take() {
                        let a = out[start].position;
                        let steps = (end - start) as f32;
                        for (j, stop) in out.iter_mut().enumerate().take(end).skip(start + 1) {
                            stop.position = a + (p - a) * (j - start) as f32 / steps;
                        }
                    }
                } else {
                    if run_start.is_none() {
                        run_start = out.len().checked_sub(1);
                    }
                    out.push(Stop {
                        position: 0.0,
                        color,
                    });
                }
            }
            StopItem::Hint(pos) => {
                let mut h = frac(*pos);
                if h < max {
                    h = max;
                }
                max = max.max(h);
                if idx > 0
                    && matches!(g.stops[idx - 1], StopItem::Color { .. })
                    && matches!(g.stops.get(idx + 1), Some(StopItem::Color { .. }))
                {
                    hints.push((out.len() - 1, h));
                }
            }
        }
    }

    // 4. Hints: the colors around one are half-way at it — a curve, drawn in pieces.
    if !hints.is_empty() {
        let mut expanded = Vec::with_capacity(out.len() + hints.len() * (HINT_STEPS - 1));
        let mut hi = 0;
        for i in 0..out.len() {
            expanded.push(out[i].clone());
            while hi < hints.len() && hints[hi].0 == i {
                let h = hints[hi].1;
                hi += 1;
                let Some(next) = out.get(i + 1) else {
                    continue;
                };
                let (pa, pb) = (out[i].position, next.position);
                if pb <= pa {
                    continue;
                }
                let t = ((h - pa) / (pb - pa)).clamp(0.0, 1.0);
                if t <= 0.0 {
                    expanded.push(Stop {
                        position: pa,
                        color: next.color.clone(),
                    });
                    continue;
                }
                if t >= 1.0 {
                    expanded.push(Stop {
                        position: pb,
                        color: out[i].color.clone(),
                    });
                    continue;
                }
                if (t - 0.5).abs() < 1e-6 {
                    continue;
                }
                let exp = 0.5f32.ln() / t.ln();
                for s in 1..HINT_STEPS {
                    let x = s as f32 / HINT_STEPS as f32;
                    expanded.push(Stop {
                        position: pa + (pb - pa) * x,
                        color: mix_values(g, &out[i].color, &next.color, x.powf(exp)),
                    });
                }
            }
        }
        out = expanded;
    }

    // Clean fractions: a position is not sent again for a difference in the last bits.
    for s in &mut out {
        s.position = if s.position.is_finite() {
            ((f64::from(s.position) * 1e6).round() / 1e6) as f32
        } else {
            0.0
        };
    }
    out
}

/// A repeating gradient whose first and last stops are at one place is the average of its
/// colors (CSS Images 3 §3.4): one color, not repeating. With a color only the host knows, the
/// average would be an expression as deep as the stops are many: it is the last color.
fn repeat_span(g: &Gradient, stops: Vec<Stop>) -> (bool, Vec<Stop>) {
    let (Some(first), Some(last)) = (stops.first(), stops.last()) else {
        return (g.repeating, stops);
    };
    if !g.repeating || last.position > first.position {
        return (g.repeating, stops);
    }
    let known = |c: &ColorValue| {
        matches!(
            c,
            ColorValue::Color(HostColor::Rgba { .. } | HostColor::P3(_))
        )
    };
    let color = if stops.iter().all(|s| known(&s.color)) {
        let mut avg = first.color.clone();
        for (k, s) in stops.iter().enumerate().skip(1) {
            avg = mix_values(g, &avg, &s.color, 1.0 / (k as f32 + 1.0));
        }
        avg
    } else {
        last.color.clone()
    };
    (
        false,
        vec![
            Stop {
                position: 0.0,
                color: color.clone(),
            },
            Stop {
                position: 1.0,
                color,
            },
        ],
    )
}

/// The value of `background-image`: `Layers`, `count` 0 for none.
pub(crate) fn value(layers: Option<Vec<Layer>>) -> StyleValue {
    StyleValue::Layers(Arc::from(layers.unwrap_or_default()))
}

/// The path of a `clip-path` in the view's coordinates (`Path`): its
/// reference box, then its shape — every shape of a kind with one command structure, so two
/// of them can be drawn frame by frame. `radii` are the used radii of the border box's corners
/// (horizontal, vertical; top-left first), for a box alone.
pub(crate) fn clip_path(
    c: &schema::ClipPath,
    g: &Geom,
    radii: [(f32, f32); 4],
    units: Units,
) -> crate::value::PathValue {
    use crate::value::{PathCmd, PathValue};
    use schema::{GeometryBox, PathCommand, Shape, ShapeRadius};
    let border = Rect {
        x: 0.0,
        y: 0.0,
        w: g.size.0.max(0.0),
        h: g.size.1.max(0.0),
    };
    let (r, radii) = match c.reference {
        GeometryBox::PaddingBox => (border.inset(g.border), inner(radii, g.border)),
        GeometryBox::ContentBox => {
            let e: [f32; 4] = std::array::from_fn(|i| g.border[i] + g.padding[i]);
            (border.inset(g.border).inset(g.padding), inner(radii, e))
        }
        GeometryBox::MarginBox => {
            let m = g.margin;
            let out = Rect {
                x: -m[3],
                y: -m[0],
                w: border.w + m[1] + m[3],
                h: border.h + m[0] + m[2],
            };
            (out, inner(radii, m.map(|v| -v)))
        }
        _ => (border, radii),
    };
    let (even_odd, commands) = match &c.shape {
        None => (false, rounded(r, radii)),
        Some(Shape::Inset { edges, round }) => {
            let at = |i: usize, basis: f32| crate::style::calc_at(&edges[i], units, basis);
            let (mut t, mut rt, mut b, mut l) = (at(0, r.h), at(1, r.w), at(2, r.h), at(3, r.w));
            // Opposite offsets that cross are scaled down to meet (CSS Shapes 1 §3.1).
            if l + rt > r.w && l + rt > 0.0 {
                let k = r.w / (l + rt);
                (l, rt) = (l * k, rt * k);
            }
            if t + b > r.h && t + b > 0.0 {
                let k = r.h / (t + b);
                (t, b) = (t * k, b * k);
            }
            let rect = Rect {
                x: r.x + l,
                y: r.y + t,
                w: (r.w - l - rt).max(0.0),
                h: (r.h - t - b).max(0.0),
            };
            let corners = fit(
                std::array::from_fn(|i| {
                    (lp(round[i].0, rect.w, units), lp(round[i].1, rect.h, units))
                }),
                rect.w,
                rect.h,
            );
            (false, rounded(rect, corners))
        }
        Some(Shape::Circle { r: radius, at }) => {
            let (cx, cy) = point(*at, r.w, r.h, units);
            let sides = [cx.abs(), (r.w - cx).abs(), cy.abs(), (r.h - cy).abs()];
            let rad = match radius {
                ShapeRadius::Length(v) => {
                    lp(*v, r.w.hypot(r.h) / std::f32::consts::SQRT_2, units).max(0.0)
                }
                ShapeRadius::ClosestSide => sides.into_iter().fold(f32::INFINITY, f32::min),
                ShapeRadius::FarthestSide => sides.into_iter().fold(0.0, f32::max),
            };
            (false, ellipse(r.x + cx, r.y + cy, rad, rad))
        }
        Some(Shape::Ellipse { rx, ry, at }) => {
            let (cx, cy) = point(*at, r.w, r.h, units);
            let axis = |v: &ShapeRadius, c: f32, side: f32| match v {
                ShapeRadius::Length(v) => lp(*v, side, units).max(0.0),
                ShapeRadius::ClosestSide => c.abs().min((side - c).abs()),
                ShapeRadius::FarthestSide => c.abs().max((side - c).abs()),
            };
            (
                false,
                ellipse(r.x + cx, r.y + cy, axis(rx, cx, r.w), axis(ry, cy, r.h)),
            )
        }
        Some(Shape::Polygon { even_odd, points }) => {
            let mut out: Vec<PathCmd> = points
                .iter()
                .enumerate()
                .map(|(i, (x, y))| {
                    let (x, y) = (
                        clean(r.x + lp(*x, r.w, units)),
                        clean(r.y + lp(*y, r.h, units)),
                    );
                    if i == 0 {
                        PathCmd::Move(x, y)
                    } else {
                        PathCmd::Line(x, y)
                    }
                })
                .collect();
            out.push(PathCmd::Close);
            (*even_odd, out)
        }
        Some(Shape::Path { even_odd, commands }) => {
            let (ox, oy) = (r.x, r.y);
            let out = commands
                .iter()
                .map(|c| match *c {
                    PathCommand::Move(x, y) => PathCmd::Move(x + ox, y + oy),
                    PathCommand::Line(x, y) => PathCmd::Line(x + ox, y + oy),
                    PathCommand::Cubic(v) => PathCmd::Cubic([
                        v[0] + ox,
                        v[1] + oy,
                        v[2] + ox,
                        v[3] + oy,
                        v[4] + ox,
                        v[5] + oy,
                    ]),
                    PathCommand::Close => PathCmd::Close,
                })
                .collect();
            (*even_odd, out)
        }
    };
    let mut commands = commands;
    commands.truncate(PathValue::MAX_COMMANDS);
    PathValue { even_odd, commands }
}

/// The radii of a box inside (or, with negative edges, outside) another by its edges
/// (top, right, bottom, left): each smaller by the edges it meets, not below 0.
fn inner(radii: [(f32, f32); 4], e: [f32; 4]) -> [(f32, f32); 4] {
    // Top-left meets left and top; top-right right and top; bottom-right right and bottom;
    // bottom-left left and bottom.
    let sides = [(3, 0), (1, 0), (1, 2), (3, 2)];
    std::array::from_fn(|i| {
        let (h, v) = radii[i];
        let (sx, sy) = sides[i];
        if h <= 0.0 || v <= 0.0 {
            return (0.0, 0.0);
        }
        ((h - e[sx]).max(0.0), (v - e[sy]).max(0.0))
    })
}

/// Radii scaled down together until each side's two fit (CSS Backgrounds 3 §5.5).
fn fit(radii: [(f32, f32); 4], w: f32, h: f32) -> [(f32, f32); 4] {
    let [tl, tr, br, bl] = radii;
    let mut f = 1.0f32;
    for (side, sum) in [
        (w, tl.0 + tr.0),
        (w, bl.0 + br.0),
        (h, tl.1 + bl.1),
        (h, tr.1 + br.1),
    ] {
        if sum > side && sum > 0.0 {
            f = f.min(side / sum);
        }
    }
    radii.map(|(x, y)| (x * f, y * f))
}

/// The magic number of a quarter circle as a cubic.
const KAPPA: f32 = 0.552_284_8;

/// A rectangle with rounded corners, always `M L C L C L C L C Z`.
fn rounded(r: Rect, radii: [(f32, f32); 4]) -> Vec<crate::value::PathCmd> {
    use crate::value::PathCmd as C;
    let [tl, tr, br, bl] = fit(radii, r.w, r.h);
    let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.w, r.y + r.h);
    let k = 1.0 - KAPPA;
    let c = |v: [f32; 6]| C::Cubic(v.map(clean));
    vec![
        C::Move(clean(x0 + tl.0), clean(y0)),
        C::Line(clean(x1 - tr.0), clean(y0)),
        c([x1 - tr.0 * k, y0, x1, y0 + tr.1 * k, x1, y0 + tr.1]),
        C::Line(clean(x1), clean(y1 - br.1)),
        c([x1, y1 - br.1 * k, x1 - br.0 * k, y1, x1 - br.0, y1]),
        C::Line(clean(x0 + bl.0), clean(y1)),
        c([x0 + bl.0 * k, y1, x0, y1 - bl.1 * k, x0, y1 - bl.1]),
        C::Line(clean(x0), clean(y0 + tl.1)),
        c([x0, y0 + tl.1 * k, x0 + tl.0 * k, y0, x0 + tl.0, y0]),
        C::Close,
    ]
}

/// An ellipse, always `M C C C C Z`, from its rightmost point clockwise.
fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<crate::value::PathCmd> {
    use crate::value::PathCmd as C;
    let (kx, ky) = (rx * KAPPA, ry * KAPPA);
    let c = |v: [f32; 6]| C::Cubic(v.map(clean));
    vec![
        C::Move(clean(cx + rx), clean(cy)),
        c([cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry]),
        c([cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy]),
        c([cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry]),
        c([cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy]),
        C::Close,
    ]
}

/// A node's last declaration of each transform property.
#[derive(Default)]
pub(crate) struct Transforms<'a> {
    /// `transform`, `translate`, `rotate`, `scale`: `Some(&[])` is `none`.
    pub lists: [Option<std::borrow::Cow<'a, [schema::TransformFn]>>; 4],
    pub origin: Option<(schema::BgPosition, schema::Length)>,
    /// `transform-box: content-box`.
    pub content: bool,
    pub perspective: Option<Option<schema::Length>>,
    pub perspective_origin: Option<schema::BgPosition>,
    pub backface: Option<schema::BackfaceVisibility>,
    pub style: Option<schema::TransformStyle>,
}

/// Whether a property is one of the background's longhands or of the transforms: the ones
/// [`Background`] and [`Transforms`] take.
pub(crate) fn is_extra(p: schema::StyleProp) -> bool {
    use schema::StyleProp as P;
    p.kind() == schema::StyleKind::Paint
        || matches!(
            p,
            P::BackgroundImage
                | P::Transform
                | P::Translate
                | P::Rotate
                | P::Scale
                | P::TransformOrigin
                | P::Perspective
                | P::PerspectiveOrigin
                | P::BackfaceVisibility
                | P::TransformStyle
        )
}

/// The styles of [`Transforms::lists`], in its order.
pub(crate) const TRANSFORM_PROPS: [schema::StyleProp; 4] = [
    schema::StyleProp::Transform,
    schema::StyleProp::Translate,
    schema::StyleProp::Rotate,
    schema::StyleProp::Scale,
];

impl<'a> Transforms<'a> {
    /// Takes `d` if it is a transform property; a CSS-wide keyword puts its initial value back
    /// (none of them inherits).
    pub(crate) fn take(&mut self, d: &'a Decl) -> bool {
        use schema::StyleProp as P;
        let slot = |p: P| TRANSFORM_PROPS.iter().position(|q| *q == p);
        match d {
            Decl::Transform(ops) => {
                let fns = ops
                    .iter()
                    .map(|op| match *op {
                        schema::TransformOp::Translate(x, y) => schema::TransformFn::Translate(
                            schema::Calc::Length(x),
                            schema::Calc::Length(y),
                            schema::Calc::Length(schema::Length::px(0.0)),
                        ),
                        schema::TransformOp::Scale(x, y) => schema::TransformFn::Scale(x, y, 1.0),
                        schema::TransformOp::Rotate(a) => {
                            schema::TransformFn::Rotate(0.0, 0.0, 1.0, a)
                        }
                    })
                    .collect::<Vec<_>>();
                self.lists[0] = Some(std::borrow::Cow::Owned(fns));
            }
            Decl::Transforms(p, fns) => {
                let Some(i) = slot(*p) else { return false };
                self.lists[i] = Some(std::borrow::Cow::Borrowed(fns));
            }
            Decl::TransformOrigin(at, z) => self.origin = Some((*at, *z)),
            Decl::TransformBox(b) => self.content = *b == schema::TransformBox::ContentBox,
            Decl::Perspective(d) => self.perspective = Some(*d),
            Decl::PerspectiveOrigin(at) => self.perspective_origin = Some(*at),
            Decl::BackfaceVisibility(b) => self.backface = Some(*b),
            Decl::TransformStyle(s) => self.style = Some(*s),
            Decl::Wide(p, _) => match p {
                P::Transform | P::Translate | P::Rotate | P::Scale => {
                    if let Some(i) = slot(*p) {
                        self.lists[i] = None;
                    }
                }
                P::TransformOrigin => self.origin = None,
                P::TransformBox => self.content = false,
                P::Perspective => self.perspective = None,
                P::PerspectiveOrigin => self.perspective_origin = None,
                P::BackfaceVisibility => self.backface = None,
                P::TransformStyle => self.style = None,
                _ => return false,
            },
            _ => return false,
        }
        true
    }

    /// Whether a value needs the node's boxes: a percentage, an origin, a content box.
    fn needs_boxes(&self) -> bool {
        let percent = |c: &schema::Calc| c.has_percent();
        self.content
            || self.origin.is_some()
            || self.perspective_origin.is_some()
            || self.lists.iter().flatten().any(|l| {
                l.iter().any(|f| match f {
                    schema::TransformFn::Translate(x, y, z) => {
                        percent(x) || percent(y) || percent(z)
                    }
                    _ => false,
                })
            })
    }

    /// The computed values (`Transform3`, `Numbers`): each style and its value,
    /// `Null` for the initial one. Without the boxes a value that needs them is left out — the
    /// core computes it after layout. `grouping` says whether the node has a property that
    /// makes `preserve-3d` compute to `flat` besides its `overflow` (in its boxes).
    pub(crate) fn values(
        &self,
        units: Units,
        paint: Option<&Paint<'_>>,
        grouping: bool,
    ) -> Vec<(schema::StyleProp, StyleValue)> {
        use schema::StyleProp as P;
        let mut out = Vec::new();
        let boxes = paint.map(|p| {
            let g = &p.geom;
            let border = Rect {
                x: 0.0,
                y: 0.0,
                w: g.size.0.max(0.0),
                h: g.size.1.max(0.0),
            };
            if self.content {
                border.inset(g.border).inset(g.padding)
            } else {
                border
            }
        });
        if self.needs_boxes() && boxes.is_none() {
            // Only what needs no boxes now; the rest after layout.
            for (i, list) in self.lists.iter().enumerate() {
                if let Some(l) = list
                    && !l.iter().any(|f| {
                        matches!(f, schema::TransformFn::Translate(x, y, z) if x.has_percent() || y.has_percent() || z.has_percent())
                    })
                    && let Some(v) = resolve_fns(l, units, Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 })
                {
                    out.push((TRANSFORM_PROPS[i], v));
                }
            }
        } else {
            let r = boxes.unwrap_or(Rect {
                x: 0.0,
                y: 0.0,
                w: 0.0,
                h: 0.0,
            });
            for (i, list) in self.lists.iter().enumerate() {
                if let Some(l) = list
                    && let Some(v) = resolve_fns(l, units, r)
                {
                    out.push((TRANSFORM_PROPS[i], v));
                }
            }
            let at = |p: schema::BgPosition| {
                let (x, y) = point(p, r.w, r.h, units);
                (clean(r.x + x), clean(r.y + y))
            };
            let content = self.content;
            match (self.origin, content) {
                (Some((p, z)), _) => {
                    let (x, y) = at(p);
                    out.push((
                        P::TransformOrigin,
                        StyleValue::Numbers(Arc::from([x, y, clean(len(z, units))])),
                    ));
                }
                (None, true) => {
                    let (x, y) = at(schema::BgPosition::CENTER);
                    out.push((
                        P::TransformOrigin,
                        StyleValue::Numbers(Arc::from([x, y, 0.0])),
                    ));
                }
                _ => {}
            }
            match (self.perspective_origin, content) {
                (Some(p), _) => {
                    let (x, y) = at(p);
                    out.push((P::PerspectiveOrigin, StyleValue::Numbers(Arc::from([x, y]))));
                }
                (None, true) => {
                    let (x, y) = at(schema::BgPosition::CENTER);
                    out.push((P::PerspectiveOrigin, StyleValue::Numbers(Arc::from([x, y]))));
                }
                _ => {}
            }
        }
        if let Some(Some(d)) = self.perspective {
            let v = len(d, units);
            if v > 0.0 {
                out.push((P::Perspective, StyleValue::Number(clean(v))));
            }
        }
        if self.backface == Some(schema::BackfaceVisibility::Hidden) {
            out.push((
                P::BackfaceVisibility,
                StyleValue::Keyword(schema::BackfaceVisibility::Hidden.code()),
            ));
        }
        // CSS's grouping rule (CSS Transforms 2 §2.2): a view whose content is flattened
        // can't keep its children in 3D.
        let clips = paint.is_some_and(|p| p.geom.clips);
        if self.style == Some(schema::TransformStyle::Preserve3d) && !grouping && !clips {
            out.push((
                P::TransformStyle,
                StyleValue::Keyword(schema::TransformStyle::Preserve3d.code()),
            ));
        }
        out
    }
}

/// A transform's functions resolved in a reference box `r`: lengths in pt, percentages of
/// its sides. `None` for `none`.
fn resolve_fns(l: &[schema::TransformFn], units: Units, r: Rect) -> Option<StyleValue> {
    use crate::value::Transform3Fn as F;
    use schema::TransformFn as T;
    if l.is_empty() {
        return None;
    }
    let at = |c: &schema::Calc, basis: f32| clean(crate::style::calc_at(c, units, basis));
    let fns: Vec<F> = l
        .iter()
        .map(|f| match f {
            T::Translate(x, y, z) => F::Translate(at(x, r.w), at(y, r.h), at(z, 0.0)),
            T::Scale(x, y, z) => F::Scale(*x, *y, *z),
            T::Rotate(x, y, z, a) => F::Rotate(*x, *y, *z, *a),
            T::Skew(x, y) => F::Skew(*x, *y),
            T::Perspective(d) => F::Perspective(d.as_ref().map_or(0.0, |d| at(d, 0.0).max(0.0))),
            T::Matrix(m) => F::Matrix(*m),
            T::Matrix3d(m) => F::Matrix3d(*m),
        })
        .collect();
    Some(StyleValue::Transform3(Arc::from(fns)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(path: &str, scale: f32) -> ImageInfo {
        ImageInfo {
            path: path.into(),
            scale,
            width: 10.0,
            height: 10.0,
            ratio: 0.0,
        }
    }

    #[test]
    fn file_prefers_exact_match_and_resolves_unique_slash_suffix() {
        let images = [
            info("dir/a/icon.png", 1.0),
            info("xicon.png", 1.0),
            info("icon.png", 1.0),
            info("assets/unique.png", 1.0),
            info("a/dup.png", 1.0),
            info("b/dup.png", 1.0),
            info("c/scaled.png", 2.0),
        ];
        let paint = Paint {
            geom: Geom {
                size: (100.0, 100.0),
                border: [0.0; 4],
                padding: [0.0; 4],
                margin: [0.0; 4],
                clips: false,
                scale: 1.0,
            },
            images: &images,
        };
        // Exact match at index 2 beats earlier suffix match at index 0.
        assert_eq!(file(&Image::Url("icon.png".into()), &paint).unwrap().0, 2);
        // Unique `/<path>` suffix match resolves without allocation.
        assert_eq!(file(&Image::Url("unique.png".into()), &paint).unwrap().0, 3);
        // Ambiguous suffix returns None.
        assert!(file(&Image::Url("dup.png".into()), &paint).is_none());
        // Non-slash suffix does not match.
        assert!(file(&Image::Url("con.png".into()), &paint).is_none());
        // Scale mismatch does not match.
        assert!(file(&Image::Url("scaled.png".into()), &paint).is_none());
    }

    #[test]
    fn stops_handles_unpositioned_runs_clamping_and_hints() {
        let red = schema::Color::rgb(255, 0, 0);
        let green = schema::Color::rgb(0, 255, 0);
        let blue = schema::Color::rgb(0, 0, 255);
        let grad = Gradient {
            kind: GradientKind::Linear(LinearDir::Angle(180.0)),
            repeating: false,
            space: schema::ColorSpace::Srgb,
            hue: schema::HueMethod::Shorter,
            stops: vec![
                StopItem::Color { color: red, at: None },
                StopItem::Hint(StopPos::Percent(20.0)),
                StopItem::Color { color: green, at: None },
                StopItem::Color { color: blue, at: None },
            ],
        };
        let s = stops(&grad, 100.0, css_values::Lens::rf(16.0), &StyleValue::Null);
        // 3 color stops + (HINT_STEPS - 1) expanded hint stops = 12 stops.
        assert_eq!(s.len(), 3 + HINT_STEPS - 1);
        assert_eq!(s[0].position, 0.0);
        // Green sits halfway between 0 and 1, right after the 9 hint stops.
        assert_eq!(s[HINT_STEPS].position, 0.5);
        assert_eq!(s[HINT_STEPS + 1].position, 1.0);
    }

    #[test]
    fn mix_values_collapses_uniform_set_to_single_color() {
        let grad = Gradient {
            kind: GradientKind::Linear(LinearDir::Angle(180.0)),
            repeating: false,
            space: schema::ColorSpace::Srgb,
            hue: schema::HueMethod::Shorter,
            stops: vec![],
        };
        let red = HostColor::Rgba { r: 255, g: 0, b: 0, a: 255 };
        let blue = HostColor::Rgba { r: 0, g: 0, b: 255, a: 255 };
        let set_same = ColorValue::Set(ColorSet::new([
            red.clone(),
            red.clone(),
            red.clone(),
            red.clone(),
            red.clone(),
            red.clone(),
        ]));
        // Mixing a uniform set with a single color yields a single Color, not a Set.
        assert!(matches!(
            mix_values(&grad, &set_same, &ColorValue::Color(blue.clone()), 0.5),
            ColorValue::Color(_)
        ));
        let set_diff = ColorValue::Set(ColorSet::new([
            red.clone(),
            red.clone(),
            red.clone(),
            blue.clone(),
            blue.clone(),
            blue.clone(),
        ]));
        assert!(matches!(
            mix_values(&grad, &set_diff, &ColorValue::Color(red), 0.5),
            ColorValue::Set(_)
        ));
    }

    #[test]
    fn mask_clip_no_clip_maps_to_border_box_clip_code() {
        assert_eq!(clip_code(BgBox::NoClip), Layer::CLIP_BORDER);
        assert_eq!(clip_code(BgBox::BorderBox), Layer::CLIP_BORDER);
        assert_eq!(clip_code(BgBox::PaddingBox), Layer::CLIP_PADDING);
        assert_eq!(clip_code(BgBox::ContentBox), Layer::CLIP_CONTENT);
        assert_eq!(clip_code(BgBox::Text), Layer::CLIP_TEXT);
    }
}
