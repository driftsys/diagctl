use crate::checks::{CheckResult, Status};
use crate::geom;
use crate::svg::Svg;

pub const OVERLAP_TOLERANCE_PX: f32 = 1.0;

pub fn check(svg: &Svg) -> CheckResult {
    let nodes = geom::nodes(svg);
    let t = OVERLAP_TOLERANCE_PX / 2.0;
    let mut overlaps = 0usize;
    for i in 0..nodes.len() {
        for j in (i + 1)..nodes.len() {
            let (a, b) = (nodes[i], nodes[j]);
            // Skip true containment (a node inside a strictly larger container).
            if (a.contains(&b) && a.area() > b.area()) || (b.contains(&a) && b.area() > a.area()) {
                continue;
            }
            if a.inset(t).intersects(&b.inset(t)) {
                overlaps += 1;
            }
        }
    }
    let status = if overlaps == 0 {
        Status::Pass
    } else {
        Status::Fail
    };
    let detail = if overlaps == 0 {
        format!("{} node(s), no overlapping pairs", nodes.len())
    } else {
        format!(
            "{overlaps} overlapping node pair(s) among {} nodes",
            nodes.len()
        )
    };
    CheckResult {
        id: "node-overlap",
        layer: 2,
        status,
        detail,
    }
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

    #[test]
    fn plantuml_clean_passes() {
        let svg = load(Path::new("tests/fixtures/plantuml-clean.svg")).unwrap();
        assert_eq!(check(&svg).status, Status::Pass);
    }

    /// PlantUML draws an invisible rectangle along each lifeline, which reaches
    /// 1 px into the participant box below it.
    #[test]
    fn plantuml_lifelines_pass() {
        let svg = load(Path::new("tests/fixtures/plantuml-lifelines.svg")).unwrap();
        let r = check(&svg);
        assert_eq!(r.status, Status::Pass);
        assert_eq!(r.detail, "4 node(s), no overlapping pairs");
    }

    /// PlantUML draws each activation bar twice (not with teoz). Nested bars, notes and frames
    /// overlap the bars on purpose.
    #[test]
    fn plantuml_activation_bars_pass() {
        for (name, nodes) in [
            ("plantuml-activation", 4),
            ("plantuml-activation-frames", 10),
        ] {
            let svg = load(Path::new(&format!("tests/fixtures/{name}.svg"))).unwrap();
            let r = check(&svg);
            assert_eq!(
                r.detail,
                format!("{nodes} node(s), no overlapping pairs"),
                "{name}"
            );
        }
    }

    #[test]
    fn a_box_drawn_twice_counts_only_with_a_label_in_it() {
        let label = |x: u32| format!(r#"<text x="{x}" y="40" font-size="14">Label</text>"#);
        for (between, status) in [
            (String::new(), Status::Pass),
            (label(20), Status::Fail),
            (format!("<g>{}</g>", label(20)), Status::Fail),
            // The label crosses the right side of the box (the second time with
            // its centre inside), the top and the bottom.
            (label(95), Status::Pass),
            (label(80), Status::Pass),
            (
                r#"<text x="20" y="15" font-size="14">Label</text>"#.to_string(),
                Status::Pass,
            ),
            (
                r#"<text x="20" y="75" font-size="14">Label</text>"#.to_string(),
                Status::Pass,
            ),
            // A third copy.
            (BOX.to_string(), Status::Pass),
        ] {
            let body =
                format!(r#"{BOX}{between}{BOX}<rect x="200" y="200" width="99" height="60"/>"#);
            assert_eq!(status_of(&body), status, "{between}");
        }
    }

    /// The third box overlaps both others, so the drawing passes only when they
    /// are left out as copies.
    #[test]
    fn only_a_box_with_the_same_bounds_is_a_copy() {
        let third = r#"<rect x="60" y="40" width="170" height="100"/>"#;
        for (other, status) in [
            (r#"x="10" y="10" width="100" height="60""#, Status::Pass),
            (r#"x="10" y="10" width="130" height="60""#, Status::Fail),
            (r#"x="10" y="10" width="100" height="90""#, Status::Fail),
            (
                r#"x="10" y="10" width="100.0078125" height="60""#,
                Status::Fail,
            ),
            (
                r#"x="10" y="10" width="100" height="60.0078125""#,
                Status::Fail,
            ),
            (
                r#"x="10.0078125" y="10" width="100" height="60""#,
                Status::Fail,
            ),
            (
                r#"x="10" y="10.0078125" width="100" height="60""#,
                Status::Fail,
            ),
        ] {
            let body = format!("{BOX}<rect {other}/>{third}");
            assert_eq!(status_of(&body), status, "{other}");
        }
    }

    #[test]
    fn a_box_drawn_twice_does_not_hide_other_overlaps() {
        let bar = r#"<rect x="300" y="100" width="10" height="100"/>"#.repeat(2);
        let second = r#"<rect x="90" y="10" width="100" height="60"/>"#;
        assert_eq!(status_of(&format!("{BOX}{second}{bar}")), Status::Fail);
    }

    /// The limit of the rule: a third box over an unlabelled pair is not seen.
    #[test]
    fn a_box_over_an_unlabelled_pair_is_not_reported() {
        let third = r#"<rect x="90" y="10" width="100" height="60"/>"#;
        let far = r#"<rect x="200" y="200" width="99" height="60"/>"#;
        assert_eq!(status_of(&format!("{BOX}{third}{far}")), Status::Fail);
        assert_eq!(status_of(&format!("{BOX}{BOX}{third}{far}")), Status::Pass);
    }

    fn status_of(body: &str) -> Status {
        let raw = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300">{body}</svg>"#
        );
        check(&Svg::parse(raw).unwrap()).status
    }

    const BOX: &str = r##"<rect x="10" y="10" width="100" height="60" fill="#eee"/>"##;

    /// The second box overlaps `BOX` by 20 px.
    #[test]
    fn only_a_box_that_paints_nothing_is_ignored() {
        for (paint, status) in [
            (r##"fill="#eee""##, Status::Fail),
            (r##"fill="#eee" fill-opacity="0.01""##, Status::Fail),
            (
                r##"fill="#eee" fill-opacity="0" stroke="#000""##,
                Status::Fail,
            ),
            (
                r##"fill="#eee" fill-opacity="0" stroke="#000" stroke-opacity="0.01""##,
                Status::Fail,
            ),
            (r##"fill="#eee" fill-opacity="0""##, Status::Pass),
            (
                r##"fill="#eee" fill-opacity="0" stroke="#000" stroke-opacity="0""##,
                Status::Pass,
            ),
            (r##"fill="#eee" visibility="hidden""##, Status::Pass),
            (r##"fill="#eee" opacity="0""##, Status::Pass),
        ] {
            let body = format!(
                r#"{BOX}<rect x="90" y="10" width="100" height="60" {paint}/>
                <rect x="10" y="200" width="100" height="60"/>"#
            );
            assert_eq!(status_of(&body), status, "{paint}");
        }
    }

    /// A shape in the same group does not hide a box, visible or not.
    #[test]
    fn a_grouped_box_counts() {
        for other in [
            r#"<rect width="400" height="300" fill-opacity="0"/>"#,
            r#"<rect width="400" height="300" visibility="hidden"/>"#,
            r#"<g opacity="0"><rect width="400" height="300"/><path d="M0 0L9 9"/></g>"#,
            r#"<rect x="92" y="212" width="5" height="5"/>"#,
        ] {
            let body = format!(
                r#"<rect x="10" y="210" width="100" height="60"/>
                <g><rect x="90" y="210" width="100" height="60"/>{other}</g>"#
            );
            assert_eq!(status_of(&body), Status::Fail, "{other}");
        }
    }

    #[test]
    fn a_box_in_a_transparent_group_counts_unless_the_opacity_is_0() {
        for (opacity, status) in [("0.5", Status::Fail), ("0", Status::Pass)] {
            let body = format!(
                r#"{BOX}<g opacity="{opacity}"><rect x="90" y="10" width="100" height="60"/></g>"#
            );
            assert_eq!(status_of(&body), status, "{opacity}");
        }
    }

    /// Exports of draw.io, which adds an invisible background next to the group
    /// that holds the drawing. The second has a white rectangle behind it.
    #[test]
    fn drawio_overlaps_fail() {
        for name in ["drawio-overlap", "drawio-overlap-background"] {
            let svg = load(Path::new(&format!("tests/fixtures/{name}.svg"))).unwrap();
            let r = check(&svg);
            assert_eq!(r.status, Status::Fail, "{name}");
            assert_eq!(
                r.detail, "1 overlapping node pair(s) among 2 nodes",
                "{name}"
            );
        }
    }

    /// The boxes in `<g>` are found only when the shape next to it is a background
    /// or paints nothing.
    #[test]
    fn a_background_does_not_hide_the_drawing_next_to_it() {
        let drawing = format!(r#"<g>{BOX}<rect x="90" y="10" width="100" height="60"/></g>"#);
        let all = r#"width="400" height="300""#;
        for (other, status) in [
            (format!("<rect {all}/>"), Status::Fail),
            (format!(r#"<rect {all} fill="none"/>"#), Status::Fail),
            (format!(r#"<rect {all} fill-opacity="0"/>"#), Status::Fail),
            (format!(r#"<g opacity="0"><rect {all}/></g>"#), Status::Fail),
            (format!("<rect {all}/>").repeat(2), Status::Fail),
            // Another part of the drawing: `<g>` is one unit of several.
            (
                r#"<rect x="200" y="200" width="90" height="60"/>"#.to_string(),
                Status::Pass,
            ),
            (
                r#"<g><rect x="200" y="200" width="90" height="60"/></g>"#.to_string(),
                Status::Pass,
            ),
        ] {
            for body in [format!("{other}{drawing}"), format!("{drawing}{other}")] {
                assert_eq!(status_of(&body), status, "{body}");
            }
            let nested = format!(r#"<g transform="scale(1)"><g>{other}{drawing}</g></g>"#);
            assert_eq!(status_of(&nested), status, "{nested}");
        }
    }

    #[test]
    fn overlap_fixture_fails() {
        let svg = load(Path::new("tests/fixtures/overlap.svg")).unwrap();
        let r = check(&svg);
        assert_eq!(r.status, Status::Fail);
        assert_eq!(r.id, "node-overlap");
    }
}
