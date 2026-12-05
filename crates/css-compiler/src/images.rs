//! The size of an image file, read from its header at build time: PNG, JPEG, GIF and
//! WebP — the formats every host decodes from bytes (iOS `UIImage(data:)`, Android
//! `BitmapFactory`, a browser's `<img>`) — and SVG, from its root element. And `data:` URLs:
//! their key in the stylesheet's image table and their bytes.

fn be16(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_be_bytes(
        d.get(at..at + 2)?.try_into().ok()?,
    )))
}

fn le16(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes(
        d.get(at..at + 2)?.try_into().ok()?,
    )))
}

fn be32(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

fn le24(d: &[u8], at: usize) -> Option<u32> {
    let b = d.get(at..at + 3)?;
    Some(u32::from(b[0]) | (u32::from(b[1]) << 8) | (u32::from(b[2]) << 16))
}

/// The width and height in pixels of a PNG, JPEG, GIF or WebP file; `None` for another file or
/// one whose header can't be read.
pub fn image_size(d: &[u8]) -> Option<(u32, u32)> {
    let size = if d.starts_with(b"\x89PNG\r\n\x1a\n") && d.get(12..16) == Some(b"IHDR") {
        (be32(d, 16)?, be32(d, 20)?)
    } else if d.starts_with(b"GIF87a") || d.starts_with(b"GIF89a") {
        (le16(d, 6)?, le16(d, 8)?)
    } else if d.starts_with(b"\xff\xd8") {
        jpeg(d)?
    } else if d.starts_with(b"RIFF") && d.get(8..12) == Some(b"WEBP") {
        webp(d)?
    } else {
        return None;
    };
    (size.0 > 0 && size.1 > 0).then_some(size)
}

/// The size in a JPEG's start-of-frame segment.
fn jpeg(d: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    loop {
        // Fill bytes before a marker.
        while *d.get(at)? == 0xff && *d.get(at + 1)? == 0xff {
            at += 1;
        }
        if *d.get(at)? != 0xff {
            return None;
        }
        let marker = *d.get(at + 1)?;
        at += 2;
        // Markers without a length.
        if marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
            continue;
        }
        let len = be16(d, at)? as usize;
        let frame = matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc);
        if frame {
            return Some((be16(d, at + 5)?, be16(d, at + 3)?));
        }
        if marker == 0xd9 || marker == 0xda || len < 2 {
            return None;
        }
        at += len;
    }
}

/// The size in a WebP's first chunk: lossy, lossless or extended.
fn webp(d: &[u8]) -> Option<(u32, u32)> {
    match d.get(12..16)? {
        b"VP8 " => {
            if d.get(23..26)? != [0x9d, 0x01, 0x2a] {
                return None;
            }
            Some((le16(d, 26)? & 0x3fff, le16(d, 28)? & 0x3fff))
        }
        b"VP8L" => {
            if *d.get(20)? != 0x2f {
                return None;
            }
            let b = d.get(21..25)?;
            let bits = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            Some(((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1))
        }
        b"VP8X" => Some((le24(d, 24)? + 1, le24(d, 27)? + 1)),
        _ => None,
    }
}

/// The image types a `data:` URL may hold here, by MIME type, and the extension of the file
/// a build writes it to.
const DATA_TYPES: &[(&str, &str)] = &[
    ("image/svg+xml", "svg"),
    ("image/png", "png"),
    ("image/jpeg", "jpg"),
    ("image/jpg", "jpg"),
    ("image/webp", "webp"),
];

/// The key of a `data:` URL of an image in the stylesheet's table: `data:`, a hash of the URL
/// (FNV-1a, 64 bits) and the file extension of its type, so the table holds no copy of the URL.
/// `None` for anything else (another type, not a `data:` URL).
pub fn data_key(url: &str) -> Option<String> {
    let (ext, _) = data_type(url)?;
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in url.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    Some(format!("data:{h:016x}.{ext}"))
}

/// A `data:` URL's file extension and whether it is base64.
fn data_type(url: &str) -> Option<(&'static str, bool)> {
    let rest = url.strip_prefix("data:")?;
    let (head, _) = rest.split_once(',')?;
    let mut parts = head.split(';');
    let mime = parts.next()?.trim().to_ascii_lowercase();
    let base64 = parts.any(|p| p.trim().eq_ignore_ascii_case("base64"));
    let ext = DATA_TYPES.iter().find(|(m, _)| *m == mime)?.1;
    Some((ext, base64))
}

/// The bytes of a `data:` URL of an image and its file extension.
pub fn data_bytes(url: &str) -> Option<(&'static str, Vec<u8>)> {
    let (ext, base64) = data_type(url)?;
    let (_, payload) = url.split_once(',')?;
    let bytes = if base64 {
        decode_base64(payload)?
    } else {
        percent_decode(payload)?
    };
    Some((ext, bytes))
}

fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

fn percent_decode(text: &str) -> Option<Vec<u8>> {
    let b = text.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    Some(out)
}

/// An SVG's intrinsic size (CSS Images 3 §5.3, SVG 2 §8.2): its root's `width` and `height` in
/// absolute units, and the ratio of its `viewBox`; `(width, height, ratio)` with 0 for what it
/// doesn't have. `None` for what is no SVG.
pub fn svg_size(d: &[u8]) -> Option<(f32, f32, f32)> {
    let text = std::str::from_utf8(d).ok()?;
    let at = text.find("<svg")?;
    let end = at + text[at..].find('>')?;
    let tag = &text[at + 4..end];
    let attr = |name: &str| -> Option<&str> {
        let mut from = 0;
        while let Some(i) = tag[from..].find(name) {
            let i = from + i;
            let before = tag[..i].chars().last();
            let after = tag[i + name.len()..].trim_start();
            if before.is_some_and(char::is_whitespace) && after.starts_with('=') {
                let v = after[1..].trim_start();
                let q = v.chars().next()?;
                if q == '"' || q == '\'' {
                    return v[1..].split(q).next();
                }
            }
            from = i + name.len();
        }
        None
    };
    let length = |v: &str| -> f32 {
        let v = v.trim();
        let (n, unit) = v.find(|c: char| c.is_ascii_alphabetic() || c == '%').map_or((v, ""), |i| v.split_at(i));
        let n: f32 = n.trim().parse().unwrap_or(0.0);
        let px = match unit {
            "" | "px" => n,
            "pt" => n * 4.0 / 3.0,
            "pc" => n * 16.0,
            "in" => n * 96.0,
            "cm" => n * 96.0 / 2.54,
            "mm" => n * 96.0 / 25.4,
            "q" | "Q" => n * 96.0 / 101.6,
            // A percentage or a font-relative length is no intrinsic size.
            _ => 0.0,
        };
        if px.is_finite() && px > 0.0 { px } else { 0.0 }
    };
    let (w, h) = (attr("width").map_or(0.0, length), attr("height").map_or(0.0, length));
    let ratio = attr("viewBox")
        .map(|v| {
            v.split(|c: char| c == ',' || c.is_whitespace())
                .filter(|p| !p.is_empty())
                .filter_map(|p| p.parse::<f32>().ok())
                .collect::<Vec<_>>()
        })
        .and_then(|n| match n.as_slice() {
            [_, _, vw, vh] if *vw > 0.0 && *vh > 0.0 => Some(vw / vh),
            _ => None,
        })
        .unwrap_or(0.0);
    // A size in one axis and a ratio give the other.
    let (w, h) = match (w > 0.0, h > 0.0, ratio > 0.0) {
        (true, false, true) => (w, w / ratio),
        (false, true, true) => (h * ratio, h),
        _ => (w, h),
    };
    Some((w, h, if w > 0.0 && h > 0.0 { 0.0 } else { ratio }))
}

/// Fills the sizes of the stylesheet's images (in pt: pixels over the candidate's resolution
/// for a raster file; an SVG's own) from their bytes: a file's through `read` (its name, as
/// the table has it), a `data:` URL's from the URL. One that can't be read keeps 0 (it is drawn
/// at its box's size, as a browser draws an image without a size).
pub fn size_images(
    sheet: &mut css_schema::StyleSheet,
    images: &[crate::ImageDecl],
    read: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
) {
    for (info, decl) in sheet.images.iter_mut().zip(images) {
        let bytes = match &decl.data {
            Some(url) => data_bytes(url).map(|(_, b)| b),
            None => read(&decl.path),
        };
        let Some(bytes) = bytes else { continue };
        if let Some((w, h)) = image_size(&bytes) {
            let scale = if decl.scale > 0.0 { decl.scale } else { 1.0 };
            info.width = w as f32 / scale;
            info.height = h as f32 / scale;
        } else if let Some((w, h, ratio)) = svg_size(&bytes) {
            info.width = w;
            info.height = h;
            info.ratio = ratio;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_sizes_and_ratios() {
        let check = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none"><path d="M20 6 9 17l-5-5"/></svg>"#;
        assert_eq!(svg_size(check), Some((24.0, 24.0, 0.0)));
        assert_eq!(svg_size(br#"<svg viewBox="0 0 40 20"/>"#), Some((0.0, 0.0, 2.0)));
        assert_eq!(svg_size(br#"<svg width='1in' viewBox='0,0,2,1'>"#), Some((96.0, 48.0, 0.0)));
        assert_eq!(svg_size(br#"<svg width="50%" stroke-width="2">"#), Some((0.0, 0.0, 0.0)));
        assert_eq!(svg_size(b"\x89PNG"), None);
    }

    #[test]
    fn data_urls() {
        let svg = "data:image/svg+xml,%3Csvg%20width='8'%20height='4'/%3E";
        let key = data_key(svg).unwrap();
        assert!(key.starts_with("data:") && key.ends_with(".svg") && key.len() == "data:".len() + 16 + 4, "{key}");
        assert_eq!(data_key(svg), Some(key));
        let (ext, bytes) = data_bytes(svg).unwrap();
        assert_eq!((ext, svg_size(&bytes)), ("svg", Some((8.0, 4.0, 0.0))));
        let png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAADCAYAAAC56t6BAAAAEklEQVR4nGP4z8DwHwYYGBgYAAf0AfpLb+qDAAAAAElFTkSuQmCC";
        let (ext, bytes) = data_bytes(png).unwrap();
        assert_eq!((ext, image_size(&bytes)), ("png", Some((2, 3))));
        assert_eq!(data_key("data:text/plain,hi"), None);
        assert_eq!(data_key("./a.svg"), None);
    }

    #[test]
    fn the_size_of_each_format() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend(320u32.to_be_bytes());
        png.extend(180u32.to_be_bytes());
        assert_eq!(image_size(&png), Some((320, 180)));
        let gif = b"GIF89a\x40\x01\xb4\x00";
        assert_eq!(image_size(gif), Some((320, 180)));
        // SOI, an APP0 of 4 bytes, SOF0 with height 180 and width 320.
        let jpg = [
            0xff, 0xd8, 0xff, 0xe0, 0x00, 0x04, 0x00, 0x00, 0xff, 0xc0, 0x00, 0x11, 0x08, 0x00,
            0xb4, 0x01, 0x40,
        ];
        assert_eq!(image_size(&jpg), Some((320, 180)));
        let mut webp = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\0\0\0\0".to_vec();
        webp.extend([0x3f, 0x01, 0x00, 0xb3, 0x00, 0x00]);
        assert_eq!(image_size(&webp), Some((320, 180)));
        assert_eq!(
            image_size(b"<svg xmlns='http://www.w3.org/2000/svg'/>"),
            None
        );
    }
}
