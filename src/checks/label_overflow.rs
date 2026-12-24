use crate::checks::{CheckResult, Status};
use crate::geom;
use crate::svg::{self, Svg};

/// Antialiasing / rounding headroom, in px.
pub const OVERFLOW_ABS_FLOOR_PX: f32 = 2.0;
/// Fraction of a label's own size tolerated past an edge — absorbs the bounded width
/// difference between the bundled font and the diagram's real font.
pub const OVERFLOW_SIZE_FRACTION: f32 = 0.15;

pub fn check(svg: &Svg) -> CheckResult {
    let tree = match svg::shaped_tree(svg) {
        Ok(t) => t,
        Err(err) => {
            return CheckResult {
                id: "label-overflow",
                layer: 2,
                status: Status::Fail,
                detail: format!("the text cannot be measured: {err}"),
            };
        }
    };
    // The canvas origin is assumed `(0,0)`, the usual case for a renderer viewBox.
    let size = tree.size();
    let (cw, ch) = (size.width(), size.height());

    let bboxes = geom::text_boxes(tree.root());

    let mut overflowing = 0usize;
    let mut worst = 0.0f32;
    for b in &bboxes {
        let (x, y, w, h) = (b.x, b.y, b.w, b.h);
        let tol_x = OVERFLOW_ABS_FLOOR_PX.max(OVERFLOW_SIZE_FRACTION * w);
        let tol_y = OVERFLOW_ABS_FLOOR_PX.max(OVERFLOW_SIZE_FRACTION * h);
        let h_over = (-x).max(x + w - cw).max(0.0);
        let v_over = (-y).max(y + h - ch).max(0.0);
        if h_over > tol_x || v_over > tol_y {
            overflowing += 1;
            worst = worst.max(h_over).max(v_over);
        }
    }

    let status = if overflowing == 0 {
        Status::Pass
    } else {
        Status::Fail
    };
    let detail = if bboxes.is_empty() {
        "no labels".to_string()
    } else if overflowing == 0 {
        format!("{} label(s) within canvas", bboxes.len())
    } else {
        format!("{overflowing} label(s) overflow viewBox; worst {worst:.0}px")
    };
    CheckResult {
        id: "label-overflow",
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

    fn run(fixture: &str) -> CheckResult {
        check(&load(Path::new(fixture)).unwrap())
    }

    /// Text without a size is 16 px, as in browsers. At 12 px it would fit.
    #[test]
    fn text_without_a_size_is_measured_at_16_px() {
        let status = |size: &str| {
            let raw = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 200"><text x="320" y="50"{size}>Eleven letters</text></svg>"#
            );
            check(&Svg::parse(raw).unwrap()).status
        };
        assert_eq!(status(r#" font-size="12""#), Status::Pass);
        assert_eq!(status(""), Status::Fail);
    }

    #[test]
    fn text_that_cannot_be_measured_fails() {
        let svg = load(Path::new("tests/fixtures/label-fits.svg")).unwrap();
        let svg = Svg {
            raw: "<svg".to_string(),
            ..svg
        };
        let r = check(&svg);
        assert_eq!(r.status, Status::Fail);
        assert!(r.detail.contains("cannot be measured"), "{}", r.detail);
    }

    #[test]
    fn label_fits_passes() {
        assert_eq!(run("tests/fixtures/label-fits.svg").status, Status::Pass);
    }

    #[test]
    fn overflowing_label_fails() {
        let r = run("tests/fixtures/label-overflow.svg");
        assert_eq!(r.status, Status::Fail);
        assert_eq!(r.id, "label-overflow");
    }

    #[test]
    fn d2_clean_passes() {
        assert_eq!(run("tests/fixtures/d2-clean.svg").status, Status::Pass);
    }

    #[test]
    fn plantuml_clean_passes() {
        assert_eq!(
            run("tests/fixtures/plantuml-clean.svg").status,
            Status::Pass
        );
    }

    #[test]
    fn in_band_no_labels_passes() {
        assert_eq!(run("tests/fixtures/in-band.svg").status, Status::Pass);
    }

    #[test]
    fn near_edge_within_tolerance_passes() {
        assert_eq!(
            run("tests/fixtures/label-near-edge.svg").status,
            Status::Pass
        );
    }

    #[test]
    fn a_label_in_a_transformed_use_is_at_its_displayed_place() {
        let status = |x: u32| {
            let raw = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 400 300"><defs><text id="t" y="40">label</text></defs><use xlink:href="#t" transform="translate({x} 0)"/></svg>"##
            );
            check(&Svg::parse(raw).unwrap()).status
        };
        assert_eq!(status(250), Status::Pass);
        assert_eq!(status(395), Status::Fail);
    }

    #[test]
    fn nested_transforms_place_a_label_from_the_outside_in() {
        // The label starts at x = 20 + 2 * x and has its baseline at y = 10 + 2 * y.
        let nested = |x: u32, y: u32| {
            let raw = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300"><g transform="translate(20 10)"><g transform="scale(2)"><g transform="translate({x} {y})"><text>label</text></g></g></g></svg>"##
            );
            check(&Svg::parse(raw).unwrap()).status
        };
        assert_eq!(nested(140, 40), Status::Pass);
        assert_eq!(nested(185, 40), Status::Fail);
        assert_eq!(nested(140, 140), Status::Pass);
        assert_eq!(nested(140, 160), Status::Fail);
    }
}
