//! `opaque-background` (`--target markdown`): either the `style` attribute of
//! the root `<svg>` sets an opaque `#ffffff` CSS background, or the first
//! painted element is a rectangle that covers the whole image, filled with the
//! contract background colour at full opacity.
//!
//! A transparent SVG shows the page colour through it, so dark text becomes
//! unreadable on a dark page (#21).
//!
//! - Elements that paint nothing are skipped: hidden elements, fully
//!   transparent fill and stroke, and groups with opacity 0.
//! - The rectangle must stay an axis-aligned rectangle after its transforms.
//! - A clip on the rectangle or its parent groups must itself be a rectangle
//!   that covers the image. A mask or a filter fails the check.
//! - Root CSS background: Chrome paints a CSS background of the root `<svg>`
//!   under the whole image inside `<img>`. This was checked with files served
//!   by GitHub; other browsers and GitLab were not checked. PlantUML writes its
//!   background this way. Only the root `style` attribute is read, after
//!   `light-dark()` and `var()` are resolved, and only a
//!   plain value: a single colour without an alpha part, plus harmless
//!   keywords. A CSS comment, `!important`, an image or any unknown token
//!   fails this rule. A `<style>` element is not read here, but `usvg` may turn
//!   a stylesheet `background-color` into a painted rectangle, which the
//!   rectangle rule then checks.
//! - When the root allows both colour schemes of a file with `light-dark()`,
//!   the background must be white in both.
//! - Text is not seen: `svg::load` has no fonts, so `usvg` drops text. Text
//!   painted before the rectangle would be hidden by it.

use crate::checks::{CheckResult, Status};
use crate::contract::BACKGROUND;
use crate::scheme::{resolve_colours, Scheme};
use crate::svg::Svg;
use usvg::tiny_skia_path::{PathSegment, Point};
use usvg::{Group, Node, Paint, Path, Rect, Size, Transform};

/// Allowed gap between the rectangle and the image edge, in px.
const EDGE_TOLERANCE_PX: f32 = 0.5;

pub fn check(svg: &Svg) -> CheckResult {
    let (status, detail) = evaluate_schemes(svg);
    CheckResult {
        id: "opaque-background",
        layer: 1,
        status,
        detail,
    }
}

/// The background must be white in each scheme that is checked.
fn evaluate_schemes(svg: &Svg) -> (Status, String) {
    let evaluate_one = |tree: &usvg::Tree, scheme: Scheme| {
        if root_css_is_white(&resolve_colours(&svg.raw, scheme)) {
            let detail = format!("opaque {BACKGROUND} root CSS background");
            return (Status::Pass, detail);
        }
        match (evaluate(tree), svg.scheme_note(scheme)) {
            ((Status::Fail, detail), note) if !note.is_empty() => {
                (Status::Fail, format!("{note}, {detail}"))
            }
            (result, _) => result,
        }
    };
    let first = evaluate_one(&svg.tree, svg.scheme);
    match &svg.dark_tree {
        Some(tree) if first.0 == Status::Pass => evaluate_one(tree, Scheme::Dark),
        _ => first,
    }
}

/// Keywords of the CSS `background` shorthand that do not paint an image.
const HARMLESS_KEYWORDS: &[&str] = &[
    "none",
    "repeat",
    "no-repeat",
    "repeat-x",
    "repeat-y",
    "scroll",
    "fixed",
    "local",
    "border-box",
    "padding-box",
    "content-box",
];

/// True when the last `background` or `background-color` declaration in the
/// root `style` attribute is exactly one colour equal to `BACKGROUND`, with no
/// alpha part, plus only `HARMLESS_KEYWORDS`.
pub fn root_css_is_white(raw: &str) -> bool {
    let Ok(doc) = crate::svg::parse_xml(raw) else {
        return false;
    };
    let Some(style) = doc.root_element().attribute("style") else {
        return false;
    };
    // Comments and `!important` change which declaration wins; do not guess.
    if style.contains("/*") || style.contains('!') {
        return false;
    }
    // Splitting on `;` ignores quotes and parentheses. An affected value
    // holds a `url(` and fails the token rule below.
    let value = style
        .split(';')
        .rev()
        .filter_map(|decl| decl.split_once(':'))
        .find(|(k, _)| {
            let k = k.trim();
            k.eq_ignore_ascii_case("background") || k.eq_ignore_ascii_case("background-color")
        })
        .map(|(_, v)| v.trim().to_ascii_lowercase());
    let Some(value) = value else {
        return false;
    };
    let mut colour = None;
    for token in css_tokens(&value) {
        if HARMLESS_KEYWORDS.contains(&token.as_str()) {
            continue;
        }
        let has_alpha = token.starts_with("rgba(")
            || token.starts_with("hsla(")
            || token.contains('/')
            || (token.starts_with('#') && matches!(token.len(), 5 | 9));
        match token.parse::<svgtypes::Color>() {
            Ok(c) if colour.is_none() && !has_alpha => colour = Some(c),
            _ => return false,
        }
    }
    colour.is_some_and(|c| {
        c.alpha == 255 && format!("#{:02x}{:02x}{:02x}", c.red, c.green, c.blue) == BACKGROUND
    })
}

/// Splits a CSS value on whitespace that is not inside parentheses.
fn css_tokens(value: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut depth = 0u32;
    for ch in value.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            c if c.is_whitespace() && depth == 0 => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
                continue;
            }
            _ => {}
        }
        current.push(ch);
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

/// What `first_painted` finds.
enum Painted<'a> {
    Path {
        path: &'a Path,
        /// The absolute transform of the path.
        ts: Transform,
        opacity: f32,
        /// Set when a parent group has a clip that does not cover the image,
        /// a mask or a filter.
        effect: bool,
    },
    Image,
}

fn evaluate(tree: &usvg::Tree) -> (Status, String) {
    let fail = |d: String| (Status::Fail, d);
    let size = tree.size();
    let Some(painted) = first_painted(tree.root(), Transform::default(), 1.0, false, size) else {
        return fail("nothing is painted; no background".to_string());
    };
    let Painted::Path {
        path,
        ts,
        opacity,
        effect,
    } = painted
    else {
        return fail("first painted element is an image, not a filled rectangle".to_string());
    };
    let Some(fill) = path.fill() else {
        return fail("first painted element has no fill".to_string());
    };
    let Some(b) = axis_rect(path.data(), ts) else {
        return fail("first painted element is not a rectangle".to_string());
    };
    if !covers(b, size) {
        return fail(format!(
            "first painted rectangle {:.1} x {:.1} px does not cover the {:.1} x {:.1} px image",
            b.width(),
            b.height(),
            size.width(),
            size.height()
        ));
    }
    if effect {
        return fail("background is clipped, masked or filtered".to_string());
    }
    let Paint::Color(c) = fill.paint() else {
        return fail("background fill is not a solid colour".to_string());
    };
    let hex = format!("#{:02x}{:02x}{:02x}", c.red, c.green, c.blue);
    if hex != BACKGROUND {
        return fail(format!("background fill is {hex}, not {BACKGROUND}"));
    }
    let alpha = fill.opacity().get() * opacity;
    if alpha < 1.0 {
        return fail(format!("background opacity is {alpha:.2}, not 1"));
    }
    (Status::Pass, format!("opaque {BACKGROUND} background"))
}

/// The first element that paints, in paint order. `opacity` is the product of
/// the parent group opacities, and `ts` the absolute transform of the parent. The
/// absolute positions of usvg are not used (see `geom`).
fn first_painted(
    g: &Group,
    ts: Transform,
    opacity: f32,
    effect: bool,
    size: Size,
) -> Option<Painted<'_>> {
    let ts = ts.pre_concat(g.transform());
    let opacity = opacity * g.opacity().get();
    if opacity <= 0.0 {
        return None;
    }
    let effect = effect
        || g.mask().is_some()
        || !g.filters().is_empty()
        || g.clip_path().is_some_and(|c| !clip_covers(c, ts, size));
    for n in g.children() {
        match n {
            Node::Group(gg) => {
                if let Some(found) = first_painted(gg, ts, opacity, effect, size) {
                    return Some(found);
                }
            }
            Node::Path(p) => {
                if crate::geom::paints(p) {
                    return Some(Painted::Path {
                        path: p,
                        ts,
                        opacity,
                        effect,
                    });
                }
            }
            Node::Image(i) => {
                if i.is_visible() {
                    return Some(Painted::Image);
                }
            }
            Node::Text(_) => {}
        }
    }
    None
}

/// True when `clip` is one rectangle that covers the image. `ts` is the absolute
/// transform of the group that has the clip. The README names the cases in which
/// usvg gives a wrong one.
fn clip_covers(clip: &usvg::ClipPath, ts: Transform, size: Size) -> bool {
    if clip.clip_path().is_some() {
        return false;
    }
    let ts = ts.pre_concat(clip.transform());
    match clip.root().children() {
        [Node::Path(p)] => axis_rect(p.data(), ts).is_some_and(|r| covers(r, size)),
        _ => false,
    }
}

/// The bounds of `data` after `ts`, when the result is an axis-aligned
/// rectangle: four distinct corners joined by edges that alternate between
/// horizontal and vertical.
fn axis_rect(data: &usvg::tiny_skia_path::Path, ts: Transform) -> Option<Rect> {
    let mut pts: Vec<Point> = Vec::new();
    for seg in data.segments() {
        match seg {
            PathSegment::MoveTo(p) if pts.is_empty() => pts.push(p),
            PathSegment::LineTo(p) => pts.push(p),
            PathSegment::Close => {}
            _ => return None,
        }
    }
    ts.map_points(&mut pts);
    let near = |a: f32, b: f32| (a - b).abs() <= EDGE_TOLERANCE_PX;
    let same = |a: Point, b: Point| near(a.x, b.x) && near(a.y, b.y);
    if pts.len() == 5 && same(pts[0], pts[4]) {
        pts.pop();
    }
    if pts.len() != 4 {
        return None;
    }
    let mut vertical = Vec::with_capacity(4);
    for i in 0..4 {
        let (a, b) = (pts[i], pts[(i + 1) % 4]);
        if same(a, b) || !(near(a.x, b.x) || near(a.y, b.y)) {
            return None;
        }
        vertical.push(near(a.x, b.x));
    }
    if vertical[0] == vertical[1] || vertical[1] == vertical[2] || vertical[2] == vertical[3] {
        return None;
    }
    Rect::from_points(&pts)
}

fn covers(r: Rect, size: Size) -> bool {
    r.left() <= EDGE_TOLERANCE_PX
        && r.top() <= EDGE_TOLERANCE_PX
        && r.right() >= size.width() - EDGE_TOLERANCE_PX
        && r.bottom() >= size.height() - EDGE_TOLERANCE_PX
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svg::load;
    use std::path::Path as FsPath;

    #[test]
    fn the_background_is_white_in_each_scheme() {
        let result = |fixture: &str| {
            let r = check(&load(&FsPath::new("tests/fixtures").join(fixture)).unwrap());
            (r.status, r.detail)
        };
        assert_eq!(result("drawio-light-theme.svg").0, Status::Pass);
        assert_eq!(result("drawio-adaptive-lines.svg").0, Status::Pass);
        assert_eq!(
            result("drawio-adaptive-background.svg"),
            (
                Status::Fail,
                "in the dark scheme, background fill is #121212, not #ffffff".to_string()
            )
        );
        let light_fails = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 90 90" style="color-scheme: light dark"><rect width="90" height="90" style="fill: light-dark(#121212, #fff)"/></svg>"#;
        assert_eq!(
            check(&Svg::parse(light_fails.to_string()).unwrap()).detail,
            "in the light scheme, background fill is #121212, not #ffffff"
        );
        let css = |background: &str| {
            let raw = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 90 90" style="color-scheme: light dark; background: {background}"/>"#
            );
            let r = check(&Svg::parse(raw).unwrap());
            (r.status, r.detail)
        };
        assert_eq!(css("light-dark(#ffffff, #ffffff)").0, Status::Pass);
        let (status, detail) = css("light-dark(#ffffff, #121212)");
        assert_eq!(status, Status::Fail);
        assert!(detail.starts_with("in the dark scheme, "), "{detail}");
        let dark = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 90 90" style="color-scheme: dark"><rect width="90" height="90" style="fill: light-dark(#fff, #121212)"/></svg>"#;
        let r = check(&Svg::parse(dark.to_string()).unwrap());
        assert!(
            r.detail.starts_with("in the dark scheme, background fill"),
            "{}",
            r.detail
        );
    }

    fn eval(body: &str) -> (Status, String) {
        let raw = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 100" width="200" height="100">{body}</svg>"#
        );
        evaluate(&usvg::Tree::from_str(&raw, &usvg::Options::default()).unwrap())
    }

    #[test]
    fn rule_table() {
        // (body, expected status, text the detail must contain)
        let cases = [
            (
                r##"<rect width="100%" height="100%" fill="#ffffff"/>"##,
                Status::Pass,
                "opaque",
            ),
            (
                r##"<rect width="200" height="100" fill="#FFF"/><rect x="10" y="10" width="5" height="5" fill="#000"/>"##,
                Status::Pass,
                "opaque",
            ),
            (
                r##"<g><rect width="200" height="100" style="fill:white"/></g>"##,
                Status::Pass,
                "opaque",
            ),
            (
                r##"<rect x="-5" y="-5" width="210" height="110" fill="#ffffff"/>"##,
                Status::Pass,
                "opaque",
            ),
            // The transforms of all parent groups count, also for a clip.
            (
                r##"<g transform="scale(2)"><g transform="scale(2)"><rect width="50" height="25" fill="#fff"/></g></g>"##,
                Status::Pass,
                "opaque",
            ),
            (
                r##"<clipPath id="c"><rect width="100" height="50"/></clipPath><g transform="scale(2)" clip-path="url(#c)"><rect width="100" height="50" fill="#fff"/></g>"##,
                Status::Pass,
                "opaque",
            ),
            // The transform of a `<use>` counts once.
            (
                r##"<defs><rect id="b" x="-50" width="200" height="100" fill="#fff"/></defs><use href="#b" transform="translate(50 0)"/>"##,
                Status::Pass,
                "opaque",
            ),
            (
                r##"<defs><rect id="b" width="160" height="80" fill="#fff"/></defs><use href="#b" transform="scale(1.2)"/>"##,
                Status::Fail,
                "192.0 x 96.0 px does not cover",
            ),
            (
                r##"<defs><rect id="b" width="200" height="100" fill="#fff"/><clipPath id="c"><rect width="160" height="80"/></clipPath></defs><use href="#b" transform="scale(1.2)" clip-path="url(#c)"/>"##,
                Status::Fail,
                "clipped",
            ),
            ("", Status::Fail, "nothing is painted"),
            (
                r##"<rect width="200" height="100" fill="none"/>"##,
                Status::Fail,
                "nothing is painted",
            ),
            (
                r##"<rect width="200" height="100" fill="transparent"/>"##,
                Status::Fail,
                "nothing is painted",
            ),
            (
                r##"<rect width="200" height="100" fill="#ffffff" fill-opacity="0"/><rect width="200" height="100" fill="#ffffff"/>"##,
                Status::Pass,
                "opaque",
            ),
            (
                r##"<rect x="10" y="10" width="20" height="20" fill="#000"/><rect width="200" height="100" fill="#ffffff"/>"##,
                Status::Fail,
                "does not cover",
            ),
            (
                r##"<rect width="199" height="100" fill="#ffffff"/>"##,
                Status::Fail,
                "does not cover",
            ),
            (
                r##"<rect width="200" height="100" fill="#fafafa"/>"##,
                Status::Fail,
                "#fafafa, not #ffffff",
            ),
            (
                r##"<rect width="200" height="100" fill="#ffffff" fill-opacity="0.5"/>"##,
                Status::Fail,
                "opacity is 0.50",
            ),
            (
                r##"<g opacity="0.9"><rect width="200" height="100" fill="#ffffff"/></g>"##,
                Status::Fail,
                "opacity is 0.90",
            ),
            (
                r##"<rect width="200" height="100" rx="10" fill="#ffffff"/>"##,
                Status::Fail,
                "not a rectangle",
            ),
            (
                r##"<circle cx="100" cy="50" r="120" fill="#ffffff"/>"##,
                Status::Fail,
                "not a rectangle",
            ),
            (
                r##"<rect width="200" height="100" fill="none" stroke="#000"/>"##,
                Status::Fail,
                "no fill",
            ),
            // Elements that paint nothing are skipped.
            (
                r##"<g opacity="0"><rect width="10" height="10" fill="#000"/></g><rect width="200" height="100" fill="#ffffff"/>"##,
                Status::Pass,
                "opaque",
            ),
            (
                r##"<rect width="10" height="10" fill="#000" opacity="0"/><rect width="200" height="100" fill="#ffffff"/>"##,
                Status::Pass,
                "opaque",
            ),
            (
                r##"<rect width="200" height="100" fill="#000" visibility="hidden"/><rect width="200" height="100" fill="#ffffff"/>"##,
                Status::Pass,
                "opaque",
            ),
            (
                r##"<rect width="200" height="100" fill="none" stroke="#000" stroke-opacity="0"/><rect width="200" height="100" fill="#ffffff"/>"##,
                Status::Pass,
                "opaque",
            ),
            // Text is dropped by usvg (no fonts), and is hidden by the rect anyway.
            (
                r##"<text x="10" y="10">Hi</text><rect width="200" height="100" fill="#ffffff"/>"##,
                Status::Pass,
                "opaque",
            ),
            // A gap on any one edge fails; 0.5 px is tolerated.
            (
                r##"<rect x="5" width="195" height="100" fill="#ffffff"/>"##,
                Status::Fail,
                "does not cover",
            ),
            (
                r##"<rect y="5" width="200" height="95" fill="#ffffff"/>"##,
                Status::Fail,
                "does not cover",
            ),
            (
                r##"<rect width="200" height="95" fill="#ffffff"/>"##,
                Status::Fail,
                "does not cover",
            ),
            (
                r##"<rect x="0.3" y="0.3" width="199.4" height="99.4" fill="#ffffff"/>"##,
                Status::Pass,
                "opaque",
            ),
            // Every channel must be ff.
            (
                r##"<rect width="200" height="100" fill="#ffff00"/>"##,
                Status::Fail,
                "#ffff00, not #ffffff",
            ),
            (
                r##"<rect width="200" height="100" fill="#ff00ff"/>"##,
                Status::Fail,
                "#ff00ff, not #ffffff",
            ),
            (
                r##"<rect width="200" height="100" fill="#00ffff"/>"##,
                Status::Fail,
                "#00ffff, not #ffffff",
            ),
            // Opacity of every parent group counts.
            (
                r##"<g opacity="0.9"><g><rect width="200" height="100" fill="#ffffff"/></g></g>"##,
                Status::Fail,
                "opacity is 0.90",
            ),
            // Shapes that cover the bounding box only partly.
            (
                r##"<path d="M0 0 L200 0 L200 100 Z" fill="#ffffff"/>"##,
                Status::Fail,
                "not a rectangle",
            ),
            (
                r##"<path d="M0 0 H200 V100 Z" fill="#ffffff"/>"##,
                Status::Fail,
                "not a rectangle",
            ),
            (
                r##"<path d="M0 0 H200 H0 V100 Z" fill="#ffffff"/>"##,
                Status::Fail,
                "not a rectangle",
            ),
            (
                r##"<path d="M0 0 L200 0 L200 100 L0 100 C50 60 50 40 0 0 Z" fill="#ffffff"/>"##,
                Status::Fail,
                "not a rectangle",
            ),
            (
                r##"<rect width="200" height="100" fill="#ffffff" transform="rotate(45 100 50)"/>"##,
                Status::Fail,
                "not a rectangle",
            ),
            (
                r##"<path d="M0 0 H200 V100 H0 Z" fill="#ffffff"/>"##,
                Status::Pass,
                "opaque",
            ),
            (
                r##"<rect width="100" height="50" fill="#ffffff" transform="scale(2)"/>"##,
                Status::Pass,
                "opaque",
            ),
            // Clips, masks and filters.
            (
                r##"<clipPath id="c"><rect width="100" height="100"/></clipPath><g clip-path="url(#c)"><rect width="200" height="100" fill="#ffffff"/></g>"##,
                Status::Fail,
                "clipped, masked or filtered",
            ),
            (
                r##"<clipPath id="c"><rect width="200" height="100"/></clipPath><g clip-path="url(#c)"><rect width="200" height="100" fill="#ffffff"/></g>"##,
                Status::Pass,
                "opaque",
            ),
            (
                r##"<mask id="m"><rect width="200" height="100" fill="#fff"/></mask><g mask="url(#m)"><rect width="200" height="100" fill="#ffffff"/></g>"##,
                Status::Fail,
                "clipped, masked or filtered",
            ),
            (
                r##"<filter id="f"><feGaussianBlur stdDeviation="2"/></filter><g filter="url(#f)"><rect width="200" height="100" fill="#ffffff"/></g>"##,
                Status::Fail,
                "clipped, masked or filtered",
            ),
            // Gradient fill.
            (
                r##"<linearGradient id="g"><stop offset="0" stop-color="#fff"/><stop offset="1" stop-color="#fff"/></linearGradient><rect width="200" height="100" fill="url(#g)"/>"##,
                Status::Fail,
                "not a solid colour",
            ),
            (
                r##"<image width="200" height="100" href="data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8/5+hHgAHggJ/PchI7wAAAABJRU5ErkJggg=="/>"##,
                Status::Fail,
                "is an image",
            ),
        ];
        for (body, want, text) in cases {
            let (status, detail) = eval(body);
            assert_eq!(status, want, "{body}: {detail}");
            assert!(detail.contains(text), "{body}: {detail}");
        }
    }

    fn eval_root_style(style: &str) -> (Status, String) {
        let raw = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" style="{style}" viewBox="0 0 200 100" width="200" height="100"><rect x="10" y="10" width="5" height="5" fill="#000"/></svg>"##
        );
        evaluate(&usvg::Tree::from_str(&raw, &usvg::Options::default()).unwrap())
    }

    #[test]
    fn viewbox_scaled_to_width() {
        let tree = |rect: &str| {
            let raw = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 200" width="200" height="100">{rect}</svg>"##
            );
            evaluate(&usvg::Tree::from_str(&raw, &usvg::Options::default()).unwrap()).0
        };
        assert_eq!(
            tree(r##"<rect width="400" height="200" fill="#fff"/>"##),
            Status::Pass
        );
        assert_eq!(
            tree(r##"<rect width="300" height="200" fill="#fff"/>"##),
            Status::Fail
        );
    }

    #[test]
    fn a_stylesheet_background_covers_a_scaled_image() {
        let raw = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 200" width="800" height="400"><style>svg{background-color:#fff}</style></svg>"##;
        let tree = usvg::Tree::from_str(raw, &usvg::Options::default()).unwrap();
        assert_eq!(evaluate(&tree).0, Status::Pass);
    }

    #[test]
    fn root_css_background_color_via_usvg() {
        assert_eq!(eval_root_style("background-color: #ffffff").0, Status::Pass);
        assert_eq!(
            eval_root_style("background-color: transparent").0,
            Status::Fail
        );
    }

    #[test]
    fn root_css_is_white_table() {
        let root = |style: &str| {
            root_css_is_white(&format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" style="{style}"/>"#
            ))
        };
        for style in [
            "background:#FFFFFF;",
            "width:66px;height:105px;background:#FFFFFF;",
            "background: white",
            "background-color: #fff",
            "BACKGROUND: rgb(255, 255, 255)",
            "background: transparent; background-color: #ffffff",
            "background: #ffffff no-repeat scroll",
            "background: #FFFFFF No-Repeat",
            "background-color: #ffffff; background-position: center",
        ] {
            assert!(root(style), "{style}");
        }
        for style in [
            "",
            "width:66px",
            "background: transparent",
            "background: #fafafa",
            "background: #ffff00",
            "background: #feffff",
            "background: #fffeff",
            "background: #fffffe",
            "background: rgba(255, 255, 255, 0.5)",
            "background: rgba(255,255,255,0.999)",
            "background: #ffffffff",
            "background: #ffff",
            "background: #ffffff url(a.png)",
            "background: #ffffff URL(a.png)",
            "background: linear-gradient(#fff, #fff)",
            "background: linear-gradient(red, blue) #ffffff",
            "background: #ffffff Linear-Gradient(red, blue)",
            "background: #fff garbage",
            "background: #fff 10px",
            "background: #fff foo(1)",
            "background: white black",
            "background: black white",
            "background-color: #ffffff; background: transparent",
            "background: transparent; background-color: transparent",
            "background:#fff;/* c */ background:transparent",
            "background: transparent !important; background-color: #fff",
            "background: #fff !important",
        ] {
            assert!(!root(style), "{style}");
        }
        assert!(!root_css_is_white("<svg"));
        // Only the root element's style attribute is read.
        assert!(!root_css_is_white(
            r#"<svg xmlns="http://www.w3.org/2000/svg"><g style="background:#fff"/></svg>"#
        ));
        assert!(!root_css_is_white(
            r#"<svg xmlns="http://www.w3.org/2000/svg"><style>svg{background:#fff}</style></svg>"#
        ));
    }

    #[test]
    fn renderer_fixtures() {
        // (fixture, expected status, text the detail must contain)
        let cases = [
            ("bg-d2.svg", Status::Pass, "opaque"),
            // The transparent rect is skipped; the first shape is small.
            ("bg-d2-transparent.svg", Status::Fail, "does not cover"),
            ("bg-drawio.svg", Status::Pass, "opaque"),
            ("bg-drawio-transparent.svg", Status::Fail, "does not cover"),
            // PlantUML writes its white background as the root CSS
            // `background` shorthand.
            ("bg-plantuml.svg", Status::Pass, "root CSS background"),
            ("md-valid.svg", Status::Pass, "opaque"),
        ];
        for (name, want, text) in cases {
            let svg = load(&FsPath::new("tests/fixtures").join(name)).unwrap();
            let r = check(&svg);
            assert_eq!(r.status, want, "{name}: {}", r.detail);
            assert!(r.detail.contains(text), "{name}: {}", r.detail);
            assert_eq!((r.id, r.layer), ("opaque-background", 1));
        }
    }
}
