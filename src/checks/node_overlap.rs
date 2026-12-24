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

    /// Nested bars, notes and frames overlap the activation bars on purpose, and the
    /// label of a divider overlaps its strip.
    #[test]
    fn plantuml_bars_and_dividers_pass() {
        for (name, nodes) in [
            ("plantuml-activation", 4),
            ("plantuml-activation-frames", 9),
            ("plantuml-activation-teoz", 4),
            ("plantuml-divider", 5),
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

    /// The place makes the width of the box inexact in `f32`.
    #[test]
    fn a_box_of_up_to_10_px_counts_only_with_a_label_in_it() {
        let label = r#"<text x="62" y="73" font-size="6">Label</text>"#;
        for (size, label, status) in [
            (r#"width="10" height="60""#, "", Status::Pass),
            (r#"width="60" height="10""#, "", Status::Pass),
            (r#"width="60" height="10""#, label, Status::Fail),
            (r#"width="10.1" height="60""#, "", Status::Fail),
            (r#"width="60" height="10.1""#, "", Status::Fail),
        ] {
            let body = format!(
                r#"{BOX}<rect x="54.505" y="65" {size}/>{label}<rect x="200" y="200" width="99" height="60"/>"#
            );
            assert_eq!(status_of(&body), status, "{size} {label}");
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
        let bar = r#"<rect x="300" y="100" width="20" height="100"/>"#.repeat(2);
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

    /// The second export has a white rectangle behind the drawing, and the third
    /// two layers.
    #[test]
    fn drawio_overlaps_fail() {
        for (name, nodes) in [
            ("drawio-overlap", 2),
            ("drawio-overlap-background", 2),
            ("drawio-overlap-layers", 4),
        ] {
            let svg = load(Path::new(&format!("tests/fixtures/{name}.svg"))).unwrap();
            let r = check(&svg);
            assert_eq!(r.status, Status::Fail, "{name}");
            assert_eq!(
                r.detail,
                format!("1 overlapping node pair(s) among {nodes} nodes"),
                "{name}"
            );
        }
    }

    #[test]
    fn boxes_in_drawio_cells_are_compared() {
        let cell = |body: &str| format!(r#"<g data-cell-id="a">{body}</g>"#);
        let rect = |x: u32, w: u32, h: u32| {
            cell(&format!(
                r#"<g transform="translate(1,1)"><rect x="{x}" y="10" width="{w}" height="{h}"/></g>"#
            ))
        };
        let (one, over, apart) = (rect(10, 100, 60), rect(90, 100, 60), rect(200, 100, 60));
        for (body, status) in [
            (format!("{one}{over}"), Status::Fail),
            (format!("{one}{apart}"), Status::Pass),
            // Layers and containers.
            (format!("{}{}", cell(&one), cell(&over)), Status::Fail),
            (
                format!("{}{}", cell(&(one.clone() + &apart)), rect(120, 60, 60)),
                Status::Pass,
            ),
            // A group that is no cell around a cell.
            (
                format!(
                    r#"{one}<g transform="translate(-60,0)">{}</g>"#,
                    rect(150, 100, 60)
                ),
                Status::Fail,
            ),
            // One cell with two parts.
            (
                cell(
                    r#"<rect x="10" y="10" width="100" height="60"/><rect x="90" y="20" width="40" height="20"/>"#,
                ),
                Status::Pass,
            ),
            // A box on the border of the container that holds it.
            (
                cell(&format!(
                    r#"<rect x="50" y="5" width="200" height="80"/>{one}"#
                )),
                Status::Pass,
            ),
        ] {
            assert_eq!(status_of(&body), status, "{body}");
        }
    }

    /// A tool that formats XML can write the attributes in these ways. A cell that
    /// has an id is not marked, but the others are.
    #[test]
    fn drawio_cells_are_found_in_every_notation() {
        for a in [
            r#"data-cell-id="a""#,
            "\n  data-cell-id='a'\n",
            r#"class="x" data-cell-id = "a""#,
        ] {
            let body = format!(
                r#"<g id="x" data-cell-id="c"><rect x="200" y="200" width="99" height="60"/></g>
                <g {a}>{BOX}</g><g {a}><rect x="90" y="10" width="100" height="60"/></g>"#
            );
            assert_eq!(status_of(&body), Status::Fail, "{a}");
        }
    }

    #[test]
    fn a_style_sheet_can_select_drawio_cells() {
        let body = format!(
            r#"<style>[data-cell-id="b"] rect {{ visibility: hidden }}</style>
            <g data-cell-id="a">{BOX}</g>
            <g data-cell-id="b"><rect x="90" y="10" width="100" height="60"/></g>"#
        );
        assert_eq!(status_of(&body), Status::Pass);
    }

    #[test]
    fn a_group_with_another_id_is_no_cell() {
        let body = format!(
            r#"<g id="a">{BOX}<g id="b"><rect x="90" y="5" width="40" height="30"/></g></g>
            <rect x="200" y="200" width="90" height="60"/>"#
        );
        let raw = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300">{body}</svg>"#
        );
        let r = check(&Svg::parse(raw).unwrap());
        assert_eq!(r.detail, "2 node(s), no overlapping pairs");
    }

    #[test]
    fn a_hidden_drawio_layer_is_not_compared() {
        let body = format!(
            r#"<g data-cell-id="a">{BOX}</g><g opacity="0"><g data-cell-id="b">
            <rect x="90" y="10" width="100" height="60"/></g></g>"#
        );
        assert_eq!(status_of(&body), Status::Pass);
    }

    /// PlantUML and D2 draw one element from several boxes.
    #[test]
    fn the_parts_of_one_element_next_to_a_background_are_not_compared() {
        let body = format!(
            r#"<rect width="400" height="300"/><g>{BOX}<rect x="90" y="5" width="40" height="30"/></g>"#
        );
        assert_eq!(status_of(&body), Status::Pass);
    }

    #[test]
    fn overlap_fixture_fails() {
        let svg = load(Path::new("tests/fixtures/overlap.svg")).unwrap();
        let r = check(&svg);
        assert_eq!(r.status, Status::Fail);
        assert_eq!(r.id, "node-overlap");
    }
}
