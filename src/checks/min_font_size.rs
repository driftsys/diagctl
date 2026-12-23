use crate::checks::{dimensions, CheckResult, Status};
use crate::contract::{COLUMN_WIDTH_PX, MIN_DISPLAYED_FONT_PX};
use crate::svg::{self, Svg};

/// Font floor for `--target html`, in user units of the root `<svg>`.
pub const MIN_FONT_SIZE: f32 = 8.0;

/// Margin for f32 rounding, so text displayed at exactly the floor passes.
const EPSILON_PX: f32 = 1e-3;

/// `--target markdown`: all text that is read must be at least
/// `MIN_DISPLAYED_FONT_PX` after the image is scaled for display.
///
/// Font sizes are in `viewBox` units. The image is displayed
/// min(`width`, column) px wide, or the full column when `width` is absent
/// or not a positive px number, so the scale is that displayed width divided
/// by the `viewBox` width. With an absent or invalid `viewBox`, user units are
/// the `width` units. A failure lists each distinct failing size once, with
/// its count.
pub fn check_markdown(svg: &Svg) -> CheckResult {
    result(evaluate_markdown(&svg.raw))
}

pub fn check(svg: &Svg) -> CheckResult {
    result(evaluate_html(&svg.raw))
}

fn result((status, detail): (Status, String)) -> CheckResult {
    CheckResult {
        id: "min-font-size",
        layer: 1,
        status,
        detail,
    }
}

fn unreadable(err: anyhow::Error) -> (Status, String) {
    (Status::Fail, format!("the text cannot be read: {err}"))
}

fn evaluate_html(raw: &str) -> (Status, String) {
    let sizes = match text_sizes(raw) {
        Ok(s) => s,
        Err(err) => return unreadable(err),
    };
    if sizes.is_empty() {
        return (Status::Pass, "no text".to_string());
    }
    let tiny = sizes
        .iter()
        .filter(|px| **px + EPSILON_PX < MIN_FONT_SIZE)
        .count();
    let min_seen = sizes.iter().copied().fold(f32::INFINITY, f32::min);
    let status = if tiny == 0 {
        Status::Pass
    } else {
        Status::Fail
    };
    (
        status,
        format!("{tiny} text run(s) below {MIN_FONT_SIZE}px; smallest {min_seen:.2}px"),
    )
}

fn evaluate_markdown(raw: &str) -> (Status, String) {
    let sizes = match text_sizes(raw) {
        Ok(s) => s,
        Err(err) => return unreadable(err),
    };
    let doc = svg::parse_xml(raw).expect("text_sizes parsed the same text");
    let scale = display_scale(doc.root_element());
    let mut failing: Vec<f32> = Vec::new();
    let mut min_seen = f32::INFINITY;
    for px in sizes {
        if px * scale + EPSILON_PX < MIN_DISPLAYED_FONT_PX {
            failing.push((px * 100.0).round() / 100.0);
        }
        min_seen = min_seen.min(px);
    }
    if !min_seen.is_finite() {
        return (Status::Pass, "no text".to_string());
    }
    if failing.is_empty() {
        return (
            Status::Pass,
            format!(
                "smallest {min_seen:.2}px x scale {scale:.3} = {:.2}px displayed",
                min_seen * scale
            ),
        );
    }
    failing.sort_by(f32::total_cmp);
    let mut sizes: Vec<String> = Vec::new();
    for group in failing.chunk_by(|a, b| a == b) {
        let px = group[0];
        let mut entry = format!("{px:.2}px -> {:.2}px", px * scale);
        if group.len() > 1 {
            entry.push_str(&format!(" (x{})", group.len()));
        }
        sizes.push(entry);
    }
    (
        Status::Fail,
        format!(
            "text below {MIN_DISPLAYED_FONT_PX}px displayed at scale {scale:.3}: {}",
            sizes.join(", ")
        ),
    )
}

/// Ratio of displayed px to user units for the root `<svg>`.
fn display_scale(root: roxmltree::Node) -> f32 {
    let width = root.attribute("width").and_then(dimensions::parse_px);
    let displayed = width.map_or(COLUMN_WIDTH_PX, |w| w.min(COLUMN_WIDTH_PX));
    let user_width = root
        .attribute("viewBox")
        .and_then(dimensions::parse_viewbox)
        .map(|(w, _)| w)
        .or(width)
        .unwrap_or(COLUMN_WIDTH_PX);
    displayed / user_width
}

/// Font size of every run of text, in user units of the root `<svg>`.
///
/// usvg resolves the size: inherited values, `<style>` sheets, `em`, `%` and
/// absolute units. Transforms count. A size that usvg does not resolve, such as
/// `var()`, `calc()`, `rem` or a rule in `@media`, counts as if it were absent.
/// Text without any size is 16 px. Hidden and blank text is skipped, but fully
/// transparent text and text outside the image count. HTML labels in a
/// `<foreignObject>`, and text in a `<pattern>` or an `<image>`, are not read.
fn text_sizes(raw: &str) -> anyhow::Result<Vec<f32>> {
    let unscaled = without_root_scale(raw)?;
    let doc = svg::parse_xml(&unscaled)?;
    let tree = usvg::Tree::from_xmltree(&doc, &svg::bundled_font_options())?;
    let mut out = Vec::new();
    collect(tree.root(), usvg::Transform::identity(), &mut out);
    Ok(out)
}

/// `raw` with a root size equal to its `viewBox`, so that usvg does not scale
/// the content of the root. Without a `viewBox` there is no such scale.
fn without_root_scale(raw: &str) -> anyhow::Result<String> {
    let mut out = raw.to_string();
    let doc = svg::parse_xml(raw)?;
    let root = doc.root_element();
    let Some((w, h)) = root
        .attribute("viewBox")
        .and_then(dimensions::parse_viewbox)
    else {
        return Ok(out);
    };
    let mut values: Vec<_> = root
        .attributes()
        .filter(|a| a.namespace().is_none())
        .filter_map(|a| match a.name() {
            "width" => Some((a.range_value(), w.to_string())),
            "height" => Some((a.range_value(), h.to_string())),
            _ => None,
        })
        .collect();
    values.sort_by_key(|(range, _)| range.start);
    for (range, value) in values.into_iter().rev() {
        out.replace_range(range, &value);
    }
    Ok(out)
}

/// `ts` is the transform of the parent. `abs_transform` is not used: usvg 0.45
/// applies the transform of a `<use>` twice in it.
fn collect(group: &usvg::Group, ts: usvg::Transform, out: &mut Vec<f32>) {
    let ts = ts.pre_concat(group.transform());
    for node in group.children() {
        match node {
            usvg::Node::Group(g) => collect(g, ts, out),
            usvg::Node::Text(text) => {
                // Height of horizontal text across its baseline, so that a skew
                // along the baseline does not count.
                let area = (ts.sx * ts.sy - ts.kx * ts.ky).abs();
                let scale = area / ts.sx.hypot(ts.ky);
                for chunk in text.chunks() {
                    for span in chunk.spans() {
                        let shown = chunk.text().get(span.start()..span.end()).unwrap_or("");
                        if span.is_visible() && !shown.trim().is_empty() {
                            out.push(span.font_size().get() * scale);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svg::load;
    use std::path::Path;

    #[test]
    fn tiny_font_fails() {
        let svg = load(Path::new("tests/fixtures/tiny-font.svg")).unwrap();
        let r = check(&svg);
        assert_eq!(r.status, Status::Fail);
        assert_eq!(r.id, "min-font-size");
    }

    #[test]
    fn font_ok_passes() {
        let svg = load(Path::new("tests/fixtures/font-ok.svg")).unwrap();
        assert_eq!(check(&svg).status, Status::Pass);
    }

    fn md(root_attrs: &str, font: &str) -> (Status, String) {
        let raw = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" {root_attrs}><text font-size="{font}">a</text></svg>"#
        );
        evaluate_markdown(&raw)
    }

    #[test]
    fn markdown_scale_table() {
        // (root attributes, font, expected status)
        let cases = [
            // viewBox 1600 shown at 800: scale 0.5.
            (
                r#"viewBox="0 0 1600 400" width="800" height="200""#,
                "22",
                Status::Pass,
            ),
            (
                r#"viewBox="0 0 1600 400" width="800" height="200""#,
                "21",
                Status::Fail,
            ),
            // No width: fills the 800 px column.
            (r#"viewBox="0 0 1600 400""#, "22", Status::Pass),
            (r#"viewBox="0 0 1600 400""#, "21", Status::Fail),
            // Width wider than the column is capped at 800.
            (
                r#"viewBox="0 0 1600 400" width="1600" height="400""#,
                "21",
                Status::Fail,
            ),
            // Width smaller than the viewBox shrinks text.
            (
                r#"viewBox="0 0 400 200" width="200" height="100""#,
                "21",
                Status::Fail,
            ),
            (
                r#"viewBox="0 0 400 200" width="200" height="100""#,
                "22",
                Status::Pass,
            ),
            // Scale 1: the 11 px floor, not the 8 px html floor.
            (
                r#"viewBox="0 0 400 200" width="400" height="200""#,
                "11",
                Status::Pass,
            ),
            (
                r#"viewBox="0 0 400 200" width="400" height="200""#,
                "10.9",
                Status::Fail,
            ),
            (
                r#"viewBox="0 0 400 200" width="400" height="200""#,
                "9px",
                Status::Fail,
            ),
            // Narrow viewBox, no width: upscaled to the column.
            (r#"viewBox="0 0 400 200""#, "6", Status::Pass),
            // No viewBox: user units are width units.
            (r#"width="400" height="200""#, "10", Status::Fail),
            (r#"width="1600" height="400""#, "21", Status::Fail),
            // Width not a positive px number: fills the column.
            (r#"viewBox="0 0 1600 400" width="100%""#, "22", Status::Pass),
            (r#"viewBox="0 0 1600 400" width="100%""#, "21", Status::Fail),
            // No width and no viewBox: scale 1.
            ("", "11", Status::Pass),
            ("", "10", Status::Fail),
            // Comma-separated viewBox.
            (r#"viewBox="0,0,1600,400" width="800""#, "21", Status::Fail),
            // Displayed at exactly 11 px despite f32 rounding.
            (
                r#"viewBox="0 0 1525 400" width="800""#,
                "20.96875",
                Status::Pass,
            ),
            // Relative to the default of 16 px.
            (r#"viewBox="0 0 400 200""#, "1em", Status::Pass),
        ];
        for (attrs, font, want) in cases {
            assert_eq!(md(attrs, font).0, want, "{attrs} font {font}");
        }
    }

    #[test]
    fn markdown_failure_reports_authored_scale_and_displayed() {
        let (status, detail) = md(r#"viewBox="0 0 1600 400" width="800" height="200""#, "14");
        assert_eq!(status, Status::Fail);
        assert_eq!(
            detail,
            "text below 11px displayed at scale 0.500: 14.00px -> 7.00px"
        );
    }

    fn md_doc(body: &str) -> (Status, String) {
        let raw = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1600 400" width="800" height="200">{body}</svg>"#
        );
        evaluate_markdown(&raw)
    }

    #[test]
    fn markdown_reports_every_failing_text() {
        let (status, detail) = md_doc(
            r#"<text font-size="30">ok</text><text font-size="16">a</text>
               <text font-size="14">b</text><text font-size="16">c</text>"#,
        );
        assert_eq!(status, Status::Fail);
        assert_eq!(
            detail,
            "text below 11px displayed at scale 0.500: 14.00px -> 7.00px, 16.00px -> 8.00px (x2)"
        );
    }

    #[test]
    fn markdown_checks_tspan_and_inline_style() {
        let (_, detail) = md_doc(r#"<text font-size="30"><tspan font-size="14">a</tspan></text>"#);
        assert!(detail.ends_with(": 14.00px -> 7.00px"), "{detail}");
        let (_, detail) = md_doc(r#"<text style="fill:#000; font-size: 12px">a</text>"#);
        assert!(detail.ends_with(": 12.00px -> 6.00px"), "{detail}");
    }

    #[test]
    fn markdown_pass_reports_smallest_displayed() {
        assert_eq!(
            md_doc(r#"<text font-size="40">a</text><text font-size="24">b</text>"#),
            (
                Status::Pass,
                "smallest 24.00px x scale 0.500 = 12.00px displayed".to_string()
            )
        );
    }

    #[test]
    fn markdown_no_text_passes() {
        assert_eq!(
            md_doc(r#"<rect width="9" height="9"/>"#),
            (Status::Pass, "no text".to_string())
        );
    }

    /// Sizes in a 400 x 200 image, rounded to 0.01.
    fn sizes(body: &str) -> Vec<f32> {
        let raw = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 400 200">{body}</svg>"#
        );
        let sizes = text_sizes(&raw).unwrap();
        sizes
            .iter()
            .map(|px| (px * 100.0).round() / 100.0)
            .collect()
    }

    #[test]
    fn sizes_are_resolved_as_a_browser_does() {
        for (body, want) in [
            (r#"<g font-size="6px"><text>a</text></g>"#, 6.0),
            (
                r#"<style>.s{font-size:6px}</style><text class="s">a</text>"#,
                6.0,
            ),
            (
                r#"<style>text{font-size:6px}</style><text font-size="20">a</text>"#,
                6.0,
            ),
            (
                r#"<style>text{font-size:6px}</style><g font-size="20"><text>a</text></g>"#,
                6.0,
            ),
            (
                r#"<style>text{font-size:6px}</style><text style="font-size:20px">a</text>"#,
                20.0,
            ),
            (
                r#"<text font-size="6" style="font-size:20px">a</text>"#,
                20.0,
            ),
            (
                r#"<g font-size="10"><text font-size="0.5em">a</text></g>"#,
                5.0,
            ),
            (
                r#"<g font-size="10"><text font-size="50%">a</text></g>"#,
                5.0,
            ),
            (r#"<text font-size="6pt">a</text>"#, 8.0),
            ("<text>a</text>", 16.0),
            (r#"<text font-size="x">a</text>"#, 16.0),
        ] {
            assert_eq!(sizes(body), [want], "{body}");
        }
    }

    #[test]
    fn transforms_change_the_size() {
        for (body, want) in [
            (
                r#"<text font-size="14" transform="scale(0.5)">a</text>"#,
                7.0,
            ),
            (
                r#"<g transform="scale(2)"><text font-size="5">a</text></g>"#,
                10.0,
            ),
            (
                r#"<text font-size="14" transform="scale(1 0.5)">a</text>"#,
                7.0,
            ),
            (
                r#"<text font-size="14" transform="scale(0.5 1)">a</text>"#,
                14.0,
            ),
            (
                r#"<text font-size="14" transform="rotate(90)">a</text>"#,
                14.0,
            ),
            (
                r#"<text font-size="14" transform="rotate(30)">a</text>"#,
                14.0,
            ),
            (
                r#"<text font-size="14" transform="rotate(90) scale(1 0.5)">a</text>"#,
                7.0,
            ),
            (r#"<text font-size="6" transform="skewX(45)">a</text>"#, 6.0),
            (
                r#"<svg width="200" height="100" viewBox="0 0 400 200"><text y="50" font-size="14">a</text></svg>"#,
                7.0,
            ),
        ] {
            assert_eq!(sizes(body), [want], "{body}");
        }
    }

    #[test]
    fn nested_and_mirrored_transforms_are_combined() {
        for (body, want) in [
            (
                r#"<g transform="scale(0.5)"><g transform="scale(0.5)"><text font-size="20">a</text></g></g>"#,
                5.0,
            ),
            (
                r#"<g transform="rotate(90)"><text font-size="14" transform="scale(1 0.5)">a</text></g>"#,
                7.0,
            ),
            (
                r#"<text font-size="20" transform="scale(-1 1)">a</text>"#,
                20.0,
            ),
            (
                r#"<text font-size="20" transform="scale(1 -1)">a</text>"#,
                20.0,
            ),
        ] {
            assert_eq!(sizes(body), [want], "{body}");
        }
    }

    #[test]
    fn transparent_text_and_text_outside_the_image_count() {
        for attrs in [r#"opacity="0""#, r#"fill-opacity="0""#, r#"x="90000""#] {
            assert_eq!(
                sizes(&format!(r#"<text font-size="6" {attrs}>a</text>"#)),
                [6.0],
                "{attrs}"
            );
        }
    }

    #[test]
    fn text_that_is_not_displayed_is_not_counted() {
        for body in [
            r#"<text font-size="6" display="none">a</text>"#,
            r#"<text font-size="6" visibility="hidden">a</text>"#,
            r#"<text font-size="6"> &#160; </text>"#,
            r#"<text font-size="6"/>"#,
            r#"<defs><text id="t" font-size="6">a</text></defs>"#,
        ] {
            assert!(sizes(body).is_empty(), "{body}");
        }
    }

    #[test]
    fn every_part_of_a_text_is_measured() {
        assert_eq!(
            sizes(r#"<text font-size="20">a<tspan font-size="6">b</tspan></text>"#),
            [20.0, 6.0]
        );
        assert_eq!(
            sizes(r#"<text font-size="20">a<tspan x="0" dy="9" font-size="6">b</tspan></text>"#),
            [20.0, 6.0]
        );
        // A blank part is not counted.
        assert_eq!(
            sizes(r#"<text font-size="20">a<tspan font-size="6">&#160;</tspan>b</text>"#),
            [20.0, 20.0]
        );
        // One size for each instance of a `<use>`.
        assert_eq!(
            sizes(
                r##"<defs><text id="t" font-size="6">a</text></defs><use xlink:href="#t"/><use xlink:href="#t" transform="scale(4)"/>"##
            ),
            [6.0, 24.0]
        );
    }

    #[test]
    fn the_root_size_still_applies_to_its_content() {
        let first = |raw: &str| (text_sizes(raw).unwrap()[0] * 100.0).round() / 100.0;
        assert_eq!(
            first(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="200"><svg width="50%" height="50%" viewBox="0 0 400 200"><text y="50" font-size="32">a</text></svg></svg>"#
            ),
            16.0
        );
        assert_eq!(
            first(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="800" viewBox="0 0 400 200"><style>svg[width] text{font-size:6px}</style><text>a</text></svg>"#
            ),
            6.0
        );
    }

    /// `width` and `height` of the root do not change the authored size.
    #[test]
    fn the_root_size_does_not_count() {
        for root in [
            r#"viewBox="0 0 400 200" width="100" height="50""#,
            r#"viewBox="0 0 400 200" width="800""#,
            r#"viewBox="0 0 400 200" width="800" height="200""#,
            r#"viewBox="0 0 400 200" width="1600" height="200" preserveAspectRatio="none""#,
            r#"viewBox="0 0 400 200" width="1600" height="200" preserveAspectRatio="xMidYMid slice""#,
            r#"viewBox="0 0 400 200" width="1600" height="200" preserveAspectRatio="slice""#,
            r#"viewBox="50 50 400 200" width="100%" height="50%""#,
            r#"viewBox="0 0 400 200" width="800" height="800""#,
            r#"width="100" height="50""#,
            "",
        ] {
            let raw = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" {root}><text font-size="14">a</text></svg>"#
            );
            let got = text_sizes(&raw).unwrap();
            assert!((got[0] - 14.0).abs() < 1e-3, "{root}: {got:?}");
        }
    }

    #[test]
    fn html_floor_is_inclusive() {
        let status = |body: &str| {
            let raw = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 200">{body}</svg>"#
            );
            evaluate_html(&raw)
        };
        assert_eq!(
            status(r#"<text font-size="8">a</text><text font-size="328" transform="scale(0.024390243)">a</text>"#).0,
            Status::Pass
        );
        assert_eq!(
            status(r#"<g font-size="7.9"><text>a</text></g><text font-size="9">a</text>"#),
            (
                Status::Fail,
                "1 text run(s) below 8px; smallest 7.90px".to_string()
            )
        );
        assert_eq!(status(""), (Status::Pass, "no text".to_string()));
    }

    #[test]
    fn sizes_that_print_the_same_are_reported_once() {
        let (_, detail) =
            md_doc(r#"<text font-size="14">a</text><text font-size="14.001">b</text>"#);
        assert!(detail.ends_with(": 14.00px -> 7.00px (x2)"), "{detail}");
    }

    #[test]
    fn text_that_cannot_be_read_fails() {
        for (status, detail) in [evaluate_html("<svg"), evaluate_markdown("<svg")] {
            assert_eq!(status, Status::Fail);
            assert!(detail.starts_with("the text cannot be read: "), "{detail}");
        }
    }

    #[test]
    fn drawio_inherited_size_fails() {
        let svg = load(Path::new("tests/fixtures/drawio-inherited-font.svg")).unwrap();
        assert_eq!(check(&svg).status, Status::Fail);
        let r = check_markdown(&svg);
        assert_eq!(r.status, Status::Fail);
        assert_eq!(
            r.detail,
            "text below 11px displayed at scale 1.000: 6.00px -> 6.00px"
        );
    }

    #[test]
    fn d2_clean_passes() {
        let svg = load(Path::new("tests/fixtures/d2-clean.svg")).unwrap();
        assert_eq!(check(&svg).status, Status::Pass);
    }
}
