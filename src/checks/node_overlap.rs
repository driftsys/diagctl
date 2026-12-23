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

    /// Two boxes that overlap by 20 px, the second one with `paint`.
    fn overlap_with(paint: &str) -> Status {
        let raw = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300">
            <rect x="10" y="10" width="100" height="60" fill="#eee"/>
            <rect x="90" y="10" width="100" height="60" {paint}/>
            <rect x="10" y="200" width="100" height="60" fill="#eee"/></svg>"##
        );
        let tree = usvg::Tree::from_str(&raw, &usvg::Options::default()).unwrap();
        check(&Svg { raw, tree }).status
    }

    #[test]
    fn only_a_box_that_paints_nothing_is_ignored() {
        for (paint, status) in [
            (r##"fill="#eee""##, Status::Fail),
            (r##"fill="#eee" fill-opacity="0.1""##, Status::Fail),
            (
                r##"fill="#eee" fill-opacity="0" stroke="#000""##,
                Status::Fail,
            ),
            (r##"fill="#eee" fill-opacity="0""##, Status::Pass),
            (
                r##"fill="#eee" fill-opacity="0" stroke="#000" stroke-opacity="0""##,
                Status::Pass,
            ),
        ] {
            assert_eq!(overlap_with(paint), status, "{paint}");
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
