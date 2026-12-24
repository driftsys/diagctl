use crate::checks::{CheckResult, Status};
use crate::geom::{self, seg, BBox};
use crate::svg::Svg;

pub const ENDPOINT_MARGIN_PX: f32 = 4.0;

pub fn check(svg: &Svg) -> CheckResult {
    let edges = geom::edges(svg);
    let nodes = geom::nodes(svg);
    let mut violations = 0usize;
    for e in &edges {
        if e.len() < 2 {
            continue;
        }
        let first = e[0];
        let last = e[e.len() - 1];
        for n in &nodes {
            // Endpoint node: the edge legitimately terminates here — not a defect.
            if point_near(first, n) || point_near(last, n) {
                continue;
            }
            let enters = e
                .windows(2)
                .any(|w| seg::segment_enters_rect(w[0], w[1], n.x, n.y, n.w, n.h));
            if enters {
                violations += 1;
            }
        }
    }
    let status = if violations == 0 {
        Status::Pass
    } else {
        Status::Fail
    };
    CheckResult {
        id: "edge-node-overlap",
        layer: 2,
        status,
        detail: format!("{violations} edge-through-unrelated-node case(s)"),
    }
}

fn point_near(p: seg::Point, n: &BBox) -> bool {
    let m = ENDPOINT_MARGIN_PX;
    p.x >= n.x - m && p.x <= n.right() + m && p.y >= n.y - m && p.y <= n.bottom() + m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svg::load;
    use std::path::Path;

    fn detail_of(name: &str) -> String {
        let path = format!("tests/fixtures/{name}.svg");
        check(&load(Path::new(&path)).unwrap()).detail
    }

    /// The second line has a label with a background, which is a cell of its own.
    #[test]
    fn a_drawio_line_through_a_box_fails() {
        for name in ["drawio-line-through-box", "drawio-labelled-line"] {
            assert_eq!(
                detail_of(name),
                "1 edge-through-unrelated-node case(s)",
                "{name}"
            );
        }
    }

    #[test]
    fn drawio_lines_may_cross_a_container() {
        assert_eq!(
            detail_of("drawio-outlines"),
            "0 edge-through-unrelated-node case(s)"
        );
    }

    #[test]
    fn d2_clean_passes() {
        let svg = load(Path::new("tests/fixtures/d2-clean.svg")).unwrap();
        assert_eq!(check(&svg).status, Status::Pass);
    }

    #[test]
    fn plantuml_frames_across_activation_bars_pass() {
        let svg = load(Path::new("tests/fixtures/plantuml-activation-frames.svg")).unwrap();
        let r = check(&svg);
        assert_eq!(r.status, Status::Pass, "{}", r.detail);
    }

    #[test]
    fn edge_through_a_wide_unlabelled_box_fails_unless_it_is_drawn_twice() {
        let bar = r##"<rect x="100" y="50" width="20" height="100" fill="#fff" stroke="#000"/>"##;
        let line = r##"<path d="M20 90L300 90" fill="none" stroke="#000"/>"##;
        for (bars, status) in [
            (bar.to_string(), Status::Fail),
            (bar.repeat(2), Status::Pass),
        ] {
            let raw = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300">{bars}{line}</svg>"#
            );
            assert_eq!(check(&Svg::parse(raw).unwrap()).status, status, "{bars}");
        }
    }

    #[test]
    fn a_line_may_cross_a_thin_box() {
        for (width, status) in [(10, Status::Pass), (11, Status::Fail)] {
            let raw = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300">
                <rect x="100" y="50" width="{width}" height="100"/>
                <path d="M20 90L300 90" fill="none" stroke="#000"/></svg>"##
            );
            assert_eq!(check(&Svg::parse(raw).unwrap()).status, status, "{width}");
        }
    }

    #[test]
    fn edge_through_node_fails() {
        let svg = load(Path::new("tests/fixtures/edge-through-node.svg")).unwrap();
        let r = check(&svg);
        assert_eq!(r.status, Status::Fail);
        assert_eq!(r.id, "edge-node-overlap");
    }

    #[test]
    fn edge_into_own_endpoint_passes() {
        let svg = load(Path::new("tests/fixtures/edge-touches-endpoint.svg")).unwrap();
        assert_eq!(check(&svg).status, Status::Pass);
    }
}
