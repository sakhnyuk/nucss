//! Yoga-compatible pixel-grid snapping for laid-out frames.
//!
//! Snapping follows Yoga's `roundLayoutResultsToPixelGrid` (`yoga/algorithm/PixelGrid.cpp`):
//! positions are rounded relative to the parent, sizes are the difference of rounded absolute
//! edges, and a measured leaf (text) is never rounded down.

/// A snapped 2D frame in logical points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Yoga's snapping of one node. `left`/`top` are relative to the parent, `parent_abs` is the
/// parent's unrounded absolute position.
#[inline]
pub fn snap(
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    parent_abs: (f64, f64),
    scale: f64,
    text: bool,
) -> Frame {
    if scale == 0.0 {
        return Frame {
            x: left as f32,
            y: top as f32,
            width: width as f32,
            height: height as f32,
        };
    }
    let abs_left = parent_abs.0 + left;
    let abs_top = parent_abs.1 + top;
    let abs_right = abs_left + width;
    let abs_bottom = abs_top + height;
    let fractional = |v: f64| {
        let s = v * scale;
        !inexact_eq(s.round(), s)
    };
    let size = |extent: f64, start: f64, end: f64| {
        if text && !fractional(extent) {
            ((extent * scale).round() / scale) as f32
        } else {
            (round(end, scale, text, false) - round(start, scale, false, text)) as f32
        }
    };
    Frame {
        x: round(left, scale, false, text) as f32,
        y: round(top, scale, false, text) as f32,
        width: size(width, abs_left, abs_right),
        height: size(height, abs_top, abs_bottom),
    }
}

/// `extent` rounded up to the pixel grid (as it is when it is on the grid already).
#[inline]
pub fn up(extent: f64, scale: f64) -> f32 {
    let s = extent * scale;
    let px = if inexact_eq(s.round(), s) {
        s.round()
    } else {
        s.ceil()
    };
    (px / scale) as f32
}

/// Yoga's `inexactEquals` for doubles.
#[inline]
pub fn inexact_eq(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.0001
}

/// Yoga's `roundValueToPixelGridDouble`, branch for branch (two of them do the same).
#[inline]
#[allow(clippy::if_same_then_else)]
pub fn round(value: f64, scale: f64, force_ceil: bool, force_floor: bool) -> f64 {
    let mut scaled = value * scale;
    let mut fractional = (scaled - scaled.trunc()).copysign(scaled);
    if fractional < 0.0 {
        fractional += 1.0;
    }
    if inexact_eq(fractional, 0.0) {
        scaled -= fractional;
    } else if inexact_eq(fractional, 1.0) {
        scaled = scaled - fractional + 1.0;
    } else if force_ceil {
        scaled = scaled - fractional + 1.0;
    } else if force_floor {
        scaled -= fractional;
    } else {
        let up = !fractional.is_nan() && (fractional > 0.5 || inexact_eq(fractional, 0.5));
        scaled = scaled - fractional + if up { 1.0 } else { 0.0 };
    }
    if scaled.is_nan() || scale.is_nan() {
        f64::NAN
    } else {
        scaled / scale
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounding_matches_yoga() {
        assert_eq!(round(2.2, 1.0, false, false), 2.0);
        assert_eq!(round(2.5, 1.0, false, false), 3.0);
        assert_eq!(round(-2.2, 1.0, false, false), -2.0);
        assert_eq!(round(2.2, 1.0, true, false), 3.0);
        assert_eq!(round(2.7, 1.0, false, true), 2.0);
        assert!((round(1.0 / 3.0, 3.0, false, false) - 1.0 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn up_to_the_pixel() {
        assert_eq!(up(16.707, 1.0), 17.0);
        assert_eq!(up(16.707, 3.0), 17.0);
        assert_eq!(up(16.5, 2.0), 16.5);
        assert_eq!(up(16.3, 2.0), 16.5);
        assert_eq!(up(20.0, 3.0), 20.0);
        assert_eq!(up(61.0 / 3.0, 3.0), (61.0f64 / 3.0) as f32);
    }

    #[test]
    fn text_is_never_rounded_down() {
        let f = snap(0.0, 0.0, 100.0, 20.33, (0.0, 0.0), 1.0, true);
        assert_eq!(f.height, 21.0);
        let f = snap(0.0, 0.0, 100.0, 20.33, (0.0, 0.0), 1.0, false);
        assert_eq!(f.height, 20.0);
    }
}
