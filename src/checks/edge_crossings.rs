use crate::checks::{CheckResult, Status};
use crate::geom::{self, seg, BBox};
use crate::svg::Svg;

pub const CROSSING_THRESHOLD: usize = 0;
pub const NODE_MARGIN_PX: f32 = 1.0;

pub fn check(svg: &Svg) -> CheckResult {
    let edges = geom::edges(svg);
    let nodes = geom::nodes(svg);
    let mut crossings = 0usize;
    for i in 0..edges.len() {
        for j in (i + 1)..edges.len() {
            crossings += count_open_crossings(&edges[i], &edges[j], &nodes);
        }
    }
    let status = if crossings > CROSSING_THRESHOLD {
        Status::Fail
    } else {
        Status::Pass
    };
    CheckResult {
        id: "edge-crossings",
        layer: 2,
        status,
        detail: format!("{crossings} open-space edge crossing(s)"),
    }
}

fn count_open_crossings(e1: &[seg::Point], e2: &[seg::Point], nodes: &[BBox]) -> usize {
    let mut n = 0;
    for a in e1.windows(2) {
        for b in e2.windows(2) {
            if let Some(p) = seg::segment_intersection(a[0], a[1], b[0], b[1]) {
                if !point_near_any_node(p, nodes) {
                    n += 1;
                }
            }
        }
    }
    n
}

fn point_near_any_node(p: seg::Point, nodes: &[BBox]) -> bool {
    let m = NODE_MARGIN_PX;
    nodes
        .iter()
        .any(|n| p.x >= n.x - m && p.x <= n.right() + m && p.y >= n.y - m && p.y <= n.bottom() + m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svg::load;
    use std::path::Path;

    /// The invisible line is in a group with a shorter visible one.
    #[test]
    fn an_invisible_line_does_not_cross() {
        let status = |opacity: &str| {
            let raw = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300" stroke="#000" fill="none">
                <path d="M10 10L390 290"/>
                <g><path d="M390 10L10 290" stroke-opacity="{opacity}"/><path d="M350 10L390 40"/></g></svg>"##
            );
            check(&Svg::parse(raw).unwrap()).status
        };
        assert_eq!(status("1"), Status::Fail);
        assert_eq!(status("0"), Status::Pass);
    }

    #[test]
    fn cross_clean_passes() {
        let svg = load(Path::new("tests/fixtures/cross-clean.svg")).unwrap();
        assert_eq!(check(&svg).status, Status::Pass);
    }

    #[test]
    fn open_crossing_fails() {
        let svg = load(Path::new("tests/fixtures/crossing.svg")).unwrap();
        let r = check(&svg);
        assert_eq!(r.status, Status::Fail);
        assert_eq!(r.id, "edge-crossings");
    }

    #[test]
    fn crossing_inside_node_is_excluded() {
        let svg = load(Path::new("tests/fixtures/crossing-at-node.svg")).unwrap();
        assert_eq!(check(&svg).status, Status::Pass);
    }

    /// A crossing inside a node is allowed. A box drawn more than once
    /// with no text wholly inside it is not a node.
    #[test]
    fn a_crossing_in_an_unlabelled_box_drawn_twice_counts() {
        let boxed = r##"<rect x="100" y="50" width="200" height="200" fill="#eee"/>"##;
        let lines = r##"<g fill="none" stroke="#000"><path d="M50 60L350 240"/></g>
            <g fill="none" stroke="#000"><path d="M50 240L350 60"/></g>"##;
        for (boxes, status) in [
            (boxed.to_string(), Status::Pass),
            (boxed.repeat(2), Status::Fail),
        ] {
            let raw = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300">{boxes}{lines}</svg>"#
            );
            assert_eq!(check(&Svg::parse(raw).unwrap()).status, status, "{boxes}");
        }
    }
}
