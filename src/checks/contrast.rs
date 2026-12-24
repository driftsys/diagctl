use crate::checks::opaque_background::root_css_is_white;
use crate::checks::{CheckResult, Status};
use crate::color;
use crate::geom::path_bbox;
use crate::scheme::{resolve_colours, Scheme};
use crate::svg::Svg;
use usvg::{Group, Node, Paint, Transform};

pub const MIN_CONTRAST: f32 = 3.0;

/// The page behind an image that has no background, in the dark scheme. This is
/// the dark page colour of draw.io.
const DARK_PAGE: (u8, u8, u8) = (0x12, 0x12, 0x12);

/// Compares each stroke with the background, in each colour scheme of the file.
/// The scheme with the lowest ratio gives the result.
pub fn check(svg: &Svg) -> CheckResult {
    let (mut low, mut min_ratio) = measure(svg, &svg.tree, svg.scheme);
    let mut scheme = svg.scheme;
    if let Some(tree) = &svg.dark_tree {
        let dark = measure(svg, tree, Scheme::Dark);
        if dark.1 < min_ratio {
            (low, min_ratio) = dark;
            scheme = Scheme::Dark;
        }
    }
    let status = if low == 0 { Status::Pass } else { Status::Fail };
    let mode = match svg.scheme_note(scheme) {
        "" => String::new(),
        note => format!(" {note}"),
    };
    let detail = if min_ratio.is_finite() {
        format!(
            "{low} low-contrast stroke(s); min ratio {min_ratio:.2}{mode} (limit {MIN_CONTRAST})"
        )
    } else {
        "no solid strokes".to_string()
    };
    CheckResult {
        id: "contrast",
        layer: 1,
        status,
        detail,
    }
}

/// The number of strokes below the limit, and the lowest ratio.
fn measure(svg: &Svg, tree: &usvg::Tree, scheme: Scheme) -> (usize, f32) {
    let size = tree.size();
    let canvas_area = size.width() * size.height();
    let page = match scheme {
        Scheme::Dark if !root_css_is_white(&resolve_colours(&svg.raw, scheme)) => DARK_PAGE,
        _ => (255, 255, 255),
    };
    let bg = background_color(tree.root(), Transform::default(), canvas_area).unwrap_or(page);
    let bg_lum = color::relative_luminance(bg.0, bg.1, bg.2);

    let mut strokes = Vec::new();
    collect_strokes(tree.root(), &mut strokes);

    let mut low = 0usize;
    let mut min_ratio = f32::INFINITY;
    for (r, g, b) in strokes {
        let ratio = color::contrast_ratio(color::relative_luminance(r, g, b), bg_lum);
        if ratio < MIN_CONTRAST {
            low += 1;
        }
        if ratio < min_ratio {
            min_ratio = ratio;
        }
    }
    (low, min_ratio)
}

fn rgb(p: &Paint) -> Option<(u8, u8, u8)> {
    match p {
        Paint::Color(c) => Some((c.red, c.green, c.blue)),
        _ => None,
    }
}

fn collect_strokes(g: &Group, out: &mut Vec<(u8, u8, u8)>) {
    for n in g.children() {
        match n {
            Node::Group(gg) => collect_strokes(gg, out),
            Node::Path(p) => {
                if let Some(c) = p.stroke().and_then(|s| rgb(s.paint())) {
                    out.push(c);
                }
            }
            _ => {}
        }
    }
}

/// `ts` is the absolute transform of the parent of `g`. The absolute positions of
/// usvg are not used (see `geom`).
fn background_color(g: &Group, ts: Transform, canvas_area: f32) -> Option<(u8, u8, u8)> {
    let ts = ts.pre_concat(g.transform());
    for n in g.children() {
        match n {
            Node::Group(gg) => {
                if let Some(c) = background_color(gg, ts, canvas_area) {
                    return Some(c);
                }
            }
            Node::Path(p) if path_bbox(p, ts).is_some_and(|b| b.area() >= 0.95 * canvas_area) => {
                let fill = p.fill().filter(|f| f.opacity().get() > 0.0);
                if let Some(c) = fill.and_then(|f| rgb(f.paint())) {
                    return Some(c);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svg::load;
    use std::path::Path;

    #[test]
    fn d2_clean_passes() {
        let svg = load(Path::new("tests/fixtures/d2-clean.svg")).unwrap();
        assert_eq!(check(&svg).status, Status::Pass);
    }

    fn result(fixture: &str) -> (Status, String) {
        let r = check(&load(&Path::new("tests/fixtures").join(fixture)).unwrap());
        (r.status, r.detail)
    }

    #[test]
    fn a_transparent_background_is_not_black() {
        let (status, detail) = result("bg-d2-transparent.svg");
        assert_eq!(status, Status::Pass);
        assert!(detail.contains("min ratio 9.92 (limit 3)"), "{detail}");
    }

    #[test]
    fn drawio_exports() {
        for (fixture, status, detail) in [
            // Dark lines on a white rectangle, light scheme only.
            (
                "drawio-light-theme.svg",
                Status::Pass,
                "0 low-contrast stroke(s); min ratio 21.00 (limit 3)",
            ),
            // The rectangle stays white, but the lines become white in dark mode.
            (
                "drawio-adaptive-lines.svg",
                Status::Fail,
                "min ratio 1.00 in the dark scheme (limit 3)",
            ),
            (
                "bg-drawio.svg",
                Status::Fail,
                "min ratio 1.00 in the dark scheme",
            ),
            // No rectangle: the lines change with the page.
            (
                "bg-drawio-transparent.svg",
                Status::Pass,
                "min ratio 18.73 in the dark scheme",
            ),
            (
                "drawio-grey-lines.svg",
                Status::Fail,
                "min ratio 2.85 (limit 3)",
            ),
            // The fill is `var(--ge-adaptive-bg, #ffffff)`.
            (
                "drawio-default-fill.svg",
                Status::Pass,
                "min ratio 21.00 (limit 3)",
            ),
        ] {
            let got = result(fixture);
            assert_eq!(got.0, status, "{fixture}: {}", got.1);
            assert!(got.1.contains(detail), "{fixture}: {}", got.1);
        }
    }

    /// The count is the one of the scheme that the detail names.
    #[test]
    fn the_worst_scheme_is_reported() {
        let detail = |scheme: &str, a: &str, b: &str| {
            let raw = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 90 90" style="color-scheme: {scheme}"><path d="M0 0H9" style="stroke: {a}"/><path d="M0 9H9" style="stroke: {b}"/></svg>"#
            );
            check(&Svg::parse(raw).unwrap()).detail
        };
        let (faint, dark_ok) = ("light-dark(#fff, #fff)", "light-dark(#000, #fff)");
        assert_eq!(
            detail("light dark", faint, dark_ok),
            "1 low-contrast stroke(s); min ratio 1.00 in the light scheme (limit 3)"
        );
        assert_eq!(
            detail(
                "dark",
                "light-dark(#000, #121212)",
                "light-dark(#000, #131313)"
            ),
            "2 low-contrast stroke(s); min ratio 1.00 in the dark scheme (limit 3)"
        );
        // The dark scheme is the worst, with 2 lines; light has 1.
        assert_eq!(
            detail(
                "light dark",
                "light-dark(#eee, #121212)",
                "light-dark(#000, #131313)"
            ),
            "2 low-contrast stroke(s); min ratio 1.00 in the dark scheme (limit 3)"
        );
        // Equal ratios: the light scheme is named.
        assert_eq!(
            detail("light dark", "light-dark(#fff, #121212)", dark_ok),
            "1 low-contrast stroke(s); min ratio 1.00 in the light scheme (limit 3)"
        );
        assert_eq!(
            detail("light", faint, dark_ok),
            "1 low-contrast stroke(s); min ratio 1.00 (limit 3)"
        );
    }

    /// Chrome paints the CSS background of the root in both schemes.
    #[test]
    fn a_white_root_background_counts_in_the_dark_scheme() {
        for (background, status) in [
            ("#ffffff", Status::Fail),
            ("light-dark(#ffffff, #ffffff)", Status::Fail),
            ("light-dark(#ffffff, #121212)", Status::Pass),
            ("transparent", Status::Pass),
        ] {
            let raw = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 90 90" style="background: {background}; color-scheme: light dark"><path d="M0 0H9" style="stroke: light-dark(#000, #fff)"/></svg>"#
            );
            assert_eq!(
                check(&Svg::parse(raw).unwrap()).status,
                status,
                "{background}"
            );
        }
    }

    #[test]
    fn a_partly_transparent_background_counts() {
        let raw = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 90 90"><rect width="90" height="90" fill="#000" fill-opacity="0.5"/><path d="M0 0H9" stroke="#000"/></svg>"##;
        assert_eq!(
            check(&Svg::parse(raw.to_string()).unwrap()).status,
            Status::Fail
        );
    }

    #[test]
    fn the_transform_of_a_use_element_counts_once() {
        // The black box covers 66 % of the image, then all of it. Only the second
        // is the background of the white line.
        for (scale, status) in [("1.3", Status::Fail), ("2", Status::Pass)] {
            let raw = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 200"><defs><rect id="b" width="250" height="125"/></defs><use href="#b" transform="scale({scale})"/><path d="M0 190H400" stroke="#fff"/></svg>"##
            );
            assert_eq!(check(&Svg::parse(raw).unwrap()).status, status, "{scale}");
        }
    }

    #[test]
    fn the_transforms_of_all_parent_groups_count() {
        let raw = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 200"><g transform="scale(2)"><g transform="scale(2)"><rect width="100" height="50"/></g></g><path d="M0 190H400" stroke="#000"/></svg>"##;
        assert_eq!(
            check(&Svg::parse(raw.to_string()).unwrap()).status,
            Status::Fail
        );
    }

    #[test]
    fn low_contrast_fails() {
        let svg = load(Path::new("tests/fixtures/low-contrast.svg")).unwrap();
        let r = check(&svg);
        assert_eq!(r.status, Status::Fail);
        assert_eq!(r.id, "contrast");
    }
}
