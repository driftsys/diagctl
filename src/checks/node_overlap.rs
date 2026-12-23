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

    fn status_of(body: &str) -> Status {
        let raw = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300">{body}</svg>"#
        );
        let tree = usvg::Tree::from_str(&raw, &usvg::Options::default()).unwrap();
        check(&Svg { raw, tree }).status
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

    /// An invisible shape does not hide the box in the same group.
    #[test]
    fn a_box_grouped_with_an_invisible_shape_counts() {
        let body = format!(
            r##"{BOX}<g><rect x="90" y="10" width="100" height="60" fill="#eee"/>
            <rect x="90" y="10" width="300" height="280" fill="#eee" fill-opacity="0"/></g>"##
        );
        assert_eq!(status_of(&body), Status::Fail);
    }

    #[test]
    fn overlap_fixture_fails() {
        let svg = load(Path::new("tests/fixtures/overlap.svg")).unwrap();
        let r = check(&svg);
        assert_eq!(r.status, Status::Fail);
        assert_eq!(r.id, "node-overlap");
    }
}
