//! Pixel parity: renders two SVG documents with resvg and compares the pixels.

use crate::svg;
use resvg::tiny_skia::{Pixmap, Transform};

/// The scales at which both documents are rendered: the SVG's own size and
/// twice that size, which shows differences in sub-pixel detail.
const SCALES: [f32; 2] = [1.0, 2.0];

/// The largest pixmap rendered, in pixels (4096 × 4096). A larger render is
/// scaled down to this area.
const MAX_PIXELS: f32 = 4096.0 * 4096.0;

/// The outcome of a comparison.
#[derive(Debug, PartialEq)]
pub enum Parity {
    /// Every pixel is equal at every scale.
    Identical,
    /// The two documents have different sizes.
    SizeDiffers,
    /// `pixels` of `total` pixels differ at `scale` (the first scale that
    /// differs).
    PixelsDiffer {
        scale: f32,
        pixels: usize,
        total: usize,
    },
    /// The second document does not parse.
    Unparsable(String),
}

/// Renders `before` and `after` at each of [`SCALES`] and compares the
/// premultiplied RGBA bytes exactly: there is no tolerance. Text is rendered
/// with the bundled font. Returns an error when `before` does not parse.
pub fn compare(before: &str, after: &str) -> Result<Parity, usvg::Error> {
    let opt = svg::bundled_font_options();
    let a = usvg::Tree::from_str(before, &opt)?;
    let b = match usvg::Tree::from_str(after, &opt) {
        Ok(tree) => tree,
        Err(err) => return Ok(Parity::Unparsable(err.to_string())),
    };
    if a.size() != b.size() {
        return Ok(Parity::SizeDiffers);
    }
    let (w, h) = (a.size().width(), a.size().height());
    let cap = (MAX_PIXELS / (w * h)).sqrt();
    let mut last = None;
    for scale in SCALES {
        let scale = scale.min(cap);
        if last == Some(scale) {
            continue;
        }
        last = Some(scale);
        let (pa, pb) = (render(&a, scale), render(&b, scale));
        let pixels = pa
            .pixels()
            .iter()
            .zip(pb.pixels())
            .filter(|(x, y)| x != y)
            .count();
        if pixels > 0 {
            return Ok(Parity::PixelsDiffer {
                scale,
                pixels,
                total: (pa.width() * pa.height()) as usize,
            });
        }
    }
    Ok(Parity::Identical)
}

/// Renders `tree` scaled by `scale` on a transparent pixmap of at least one
/// pixel.
fn render(tree: &usvg::Tree, scale: f32) -> Pixmap {
    let w = (tree.size().width() * scale).ceil().max(1.0) as u32;
    let h = (tree.size().height() * scale).ceil().max(1.0) as u32;
    let mut pixmap = Pixmap::new(w, h).expect("the size is at least 1 × 1");
    resvg::render(
        tree,
        Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="10" height="10" fill="#f00"/></svg>"##;

    #[test]
    fn same_document_is_identical() {
        assert_eq!(compare(RED, RED).unwrap(), Parity::Identical);
    }

    #[test]
    fn whitespace_and_comments_do_not_change_pixels() {
        let spaced = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"20\" height=\"10\">\n  <!-- c -->\n  <rect width=\"10\" height=\"10\" fill=\"#f00\"/>\n</svg>\n";
        assert_eq!(compare(spaced, RED).unwrap(), Parity::Identical);
    }

    #[test]
    fn one_changed_colour_is_counted_at_1x() {
        let blue = RED.replace("#f00", "#00f");
        assert_eq!(
            compare(RED, &blue).unwrap(),
            Parity::PixelsDiffer {
                scale: 1.0,
                pixels: 100,
                total: 200,
            }
        );
    }

    #[test]
    fn sub_pixel_change_is_seen() {
        // A 0.1 px change is hard to see but changes the antialiased
        // edge pixels.
        let shifted = RED.replace("width=\"10\" height", "width=\"10.1\" height");
        assert!(matches!(
            compare(RED, &shifted).unwrap(),
            Parity::PixelsDiffer { .. }
        ));
    }

    #[test]
    fn text_is_rendered() {
        let text = |s: &str| {
            format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"40\" height=\"20\"><text x=\"2\" y=\"15\" font-family=\"Nope\" font-size=\"12\">{s}</text></svg>")
        };
        assert!(matches!(
            compare(&text("ab"), &text("ba")).unwrap(),
            Parity::PixelsDiffer { .. }
        ));
    }

    #[test]
    fn size_change_is_reported() {
        let wide = RED.replace("width=\"20\"", "width=\"21\"");
        assert_eq!(compare(RED, &wide).unwrap(), Parity::SizeDiffers);
    }

    #[test]
    fn unparsable_after_is_reported() {
        assert!(matches!(
            compare(RED, "<svg").unwrap(),
            Parity::Unparsable(_)
        ));
    }

    #[test]
    fn large_documents_are_scaled_down() {
        let big = r##"<svg xmlns="http://www.w3.org/2000/svg" width="8000" height="8000"><rect width="10" height="10" fill="#f00"/></svg>"##;
        assert_eq!(compare(big, big).unwrap(), Parity::Identical);
    }
}
