use crate::checks::{CheckResult, Status};
use crate::geom::{self, LabelWidth};
use crate::svg::{self, Svg};

/// Antialiasing / rounding headroom, in px.
pub const OVERFLOW_ABS_FLOOR_PX: f32 = 2.0;
/// Fraction of a label's own size tolerated past an edge — absorbs the bounded width
/// difference between the bundled font and the diagram's real font.
pub const OVERFLOW_SIZE_FRACTION: f32 = 0.15;
/// How many times wider a label can be in the bundled font than in the font of the
/// diagram. Arial Narrow, the narrowest font measured, gave 1.47.
pub const FONT_WIDTH_RATIO: f32 = 1.5;

pub fn check(svg: &Svg) -> CheckResult {
    let tree = match svg::shaped_tree_with_cells(svg) {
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

    let labels = geom::node_labels(&tree);
    let too_wide: Vec<f32> = labels
        .iter()
        .map(|l| {
            let width = match l.width {
                LabelWidth::Exact(w) => w,
                LabelWidth::Measured(w) => w / FONT_WIDTH_RATIO,
            };
            width - l.node.w
        })
        .filter(|over| *over > OVERFLOW_ABS_FLOOR_PX)
        .collect();

    let mut faults = Vec::new();
    if overflowing > 0 {
        faults.push(format!(
            "{overflowing} label(s) overflow viewBox; worst {worst:.0}px"
        ));
    }
    if !too_wide.is_empty() {
        let worst = too_wide.iter().copied().fold(0.0, f32::max);
        faults.push(format!(
            "{} label(s) wider than their node; worst {worst:.0}px",
            too_wide.len()
        ));
    }
    let status = if faults.is_empty() {
        Status::Pass
    } else {
        Status::Fail
    };
    let detail = if bboxes.is_empty() {
        "no labels".to_string()
    } else if faults.is_empty() {
        format!(
            "{} label(s) within canvas; {} compared with their node",
            bboxes.len(),
            labels.len()
        )
    } else {
        faults.join("; ")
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

    fn svg(body: &str) -> CheckResult {
        let raw = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 900 300">{body}<g><rect x="800" y="200" width="80" height="60" fill="#eee"/></g></svg>"##
        );
        check(&Svg::parse(raw).unwrap())
    }

    /// `detail` of a drawing that passes, without the count for the canvas.
    fn compared(r: &CheckResult) -> &str {
        assert_eq!(r.status, Status::Pass, "{}", r.detail);
        r.detail.split_once("; ").unwrap().1
    }

    /// D2: labels on a box, a circle and a container are compared. Those below a box and
    /// on a line are not, nor is the one on an edge, whose middle is just above it.
    #[test]
    fn d2_labels_that_fit_their_node_pass() {
        let r = run("tests/fixtures/label-node-d2.svg");
        assert_eq!(compared(&r), "3 compared with their node");
    }

    #[test]
    fn a_d2_label_wider_than_its_box_fails() {
        let r = run("tests/fixtures/label-node-d2-wide.svg");
        assert_eq!(r.status, Status::Fail);
        assert_eq!(r.detail, "1 label(s) wider than their node; worst 172px");
    }

    /// PlantUML gives the width of each label, so a little more than 2 px too many are enough.
    #[test]
    fn a_plantuml_label_is_compared_exactly() {
        let raw = std::fs::read_to_string("tests/fixtures/label-node-plantuml.svg").unwrap();
        assert!(raw.contains(r#"width="199.8125""#) && raw.contains(r#"textLength="179.8125""#));
        let with_box = |w: &str| {
            let raw = raw.replace(r#"width="199.8125""#, &format!(r#"width="{w}""#));
            check(&Svg::parse(raw).unwrap())
        };
        assert_eq!(
            compared(&with_box("199.8125")),
            "2 compared with their node"
        );
        assert_eq!(compared(&with_box("177.9")), "2 compared with their node");
        let r = with_box("177.7");
        assert_eq!(r.status, Status::Fail);
        assert_eq!(r.detail, "1 label(s) wider than their node; worst 2px");
    }

    /// draw.io: tight labels on the left, on the right and in Arial Narrow, a box
    /// that covers the label of another, and a line label over a smaller box.
    #[test]
    fn a_draw_io_label_is_compared_with_the_box_of_its_cell() {
        let raw = std::fs::read_to_string("tests/fixtures/label-node-drawio.svg").unwrap();
        let r = check(&Svg::parse(raw.clone()).unwrap());
        assert_eq!(compared(&r), "8 compared with their node");

        let narrow = raw.replacen(r#"width="134""#, r#"width="80""#, 1);
        assert_ne!(narrow, raw);
        let r = check(&Svg::parse(narrow).unwrap());
        assert_eq!(r.status, Status::Fail);
        assert!(
            r.detail.starts_with("1 label(s) wider than their node"),
            "{}",
            r.detail
        );
    }

    /// The label is much wider than the box in all these cases, except on the background.
    #[test]
    fn labels_that_are_not_on_the_box_of_their_group_are_not_compared() {
        let text = "a label that is much wider than its box";
        let status = |body: String| compared(&svg(&body)).to_string();
        let none = "0 compared with their node";
        let rect = |w: u32, h: u32| {
            format!(r##"<rect x="200" y="100" width="{w}" height="{h}" fill="#eee"/>"##)
        };
        // On the right, on the left, above and below the box.
        for at in [
            r#"x="250" y="130""#,
            r#"x="190" y="130" text-anchor="end" font-size="8""#,
            r#"x="100" y="90""#,
            r#"x="100" y="160""#,
        ] {
            let body = format!("<g>{}<text {at}>{text}</text></g>", rect(40, 40));
            assert_eq!(status(body), none, "{at}");
        }
        // Rotated, on a decoration, on an outline, and in another group.
        let on = format!(r#"<text x="100" y="122">{text}</text>"#);
        for body in [
            format!(
                r#"<g>{}<g transform="rotate(20 220 120)">{on}</g></g>"#,
                rect(40, 40)
            ),
            format!("<g>{}{on}</g>", rect(10, 40)),
            format!(
                r##"<g><rect x="200" y="100" width="40" height="40" fill="none" stroke="#000"/>{on}</g>"##
            ),
            format!("<g>{}</g><g>{on}</g>", rect(40, 40)),
            // On the background.
            format!(
                r##"<g><rect width="900" height="300" fill="#eee"/><text x="300" y="122">{text}</text></g>"##
            ),
        ] {
            assert_eq!(status(body.clone()), none, "{body}");
        }
        let r = svg(&format!("<g>{}{on}</g>", rect(40, 40)));
        assert_eq!(r.status, Status::Fail);
    }

    /// The box that usvg gives a text with `textLength` is wider than that length when
    /// the bundled font is narrower than the real one, as for Chinese in PlantUML.
    #[test]
    fn the_width_in_the_file_counts_and_not_the_measured_box() {
        let label = |attributes: &str, text: &str| {
            svg(&format!(
                r##"<g transform="scale(2)"><rect x="100" y="50" width="80" height="40" fill="#eee"/><text x="140" y="75" text-anchor="middle" {attributes}>{text}</text></g>"##
            ))
        };
        for text in ["ii", "i"] {
            let r = label(r#"textLength="60""#, text);
            assert_eq!(compared(&r), "1 compared with their node");
        }
        // Twice the size: the label is 170 px wide and the box 160 px.
        let r = label(r#"textLength="85""#, "ii");
        assert_eq!(r.detail, "1 label(s) wider than their node; worst 10px");
        // The length of a part is not the length of the label.
        let part = r#"a label that is far too long <tspan textLength="20">for it</tspan>"#;
        assert_eq!(label("", part).status, Status::Fail);
    }

    #[test]
    fn every_label_of_a_node_counts() {
        let r = svg(
            r##"<g><rect x="200" y="100" width="60" height="90" fill="#eee"/><text x="205" y="120">one</text><text x="205" y="140">a line that is far too long</text><text x="205" y="160">a line that is too long</text></g>"##,
        );
        assert!(r.detail.starts_with("2 label(s) wider"), "{}", r.detail);
        let one = svg(
            r##"<g><rect x="200" y="100" width="60" height="90" fill="#eee"/><text x="205" y="140">a line that is far too long</text></g>"##,
        );
        let worst = |r: &CheckResult| r.detail.split_once("worst").unwrap().1.to_string();
        assert_eq!(worst(&r), worst(&one));
    }

    /// The outline around the filled box belongs to the node.
    #[test]
    fn the_box_of_a_node_holds_all_its_shapes() {
        let r = svg(
            r##"<g><rect x="220" y="110" width="160" height="60" fill="#eee"/><rect x="200" y="100" width="200" height="80" fill="none" stroke="#000"/><text x="210" y="140" textLength="180">label</text></g>"##,
        );
        assert_eq!(compared(&r), "1 compared with their node");
    }

    /// A line in D2 whose arrowhead is larger than the rest of it.
    #[test]
    fn the_label_of_a_line_is_not_compared_with_its_arrowhead() {
        let line = |class: &str| {
            svg(&format!(
                r##"<g><path class="{class}" d="M220 100V140" fill="none" stroke="#000"/><circle cx="220" cy="120" r="18" fill="#000"/><text x="100" y="125">a label that is much wider than the arrowhead</text></g>"##
            ))
        };
        assert_eq!(
            compared(&line("connection stroke-B1")),
            "0 compared with their node"
        );
        assert_eq!(line("other").status, Status::Fail);
    }

    #[test]
    fn text_that_is_not_shown_is_not_read() {
        let text = r#"<text x="100" y="122">a label that is much wider than its box</text>"#;
        for hidden in [
            format!(r#"<g opacity="0">{text}</g>"#),
            format!(r#"<g visibility="hidden">{text}</g>"#),
            format!("<switch>{text}</switch>"),
        ] {
            let r = svg(&format!(
                r##"<g><rect x="200" y="100" width="40" height="40" fill="#eee"/>{hidden}</g><text x="10" y="20">a</text>"##
            ));
            assert_eq!(compared(&r), "0 compared with their node", "{hidden}");
        }
    }

    /// The title of a draw.io container, which holds another cell.
    #[test]
    fn the_title_of_a_draw_io_container_is_compared() {
        let r = svg(
            r##"<g data-cell-id="1"><g data-cell-id="2"><rect x="200" y="50" width="60" height="150" fill="#eee"/><text x="205" y="70">a title that is far too long</text><g data-cell-id="3"><rect x="210" y="100" width="40" height="40" fill="#ddd"/></g></g></g>"##,
        );
        assert!(r.detail.starts_with("1 label(s) wider"), "{}", r.detail);
    }

    #[test]
    fn both_faults_are_reported() {
        let r = svg(
            r##"<g><rect x="860" y="100" width="30" height="40" fill="#eee"/><text x="800" y="122">a label that leaves the image</text></g>"##,
        );
        assert_eq!(r.status, Status::Fail);
        assert!(r.detail.contains("overflow viewBox"), "{}", r.detail);
        assert!(r.detail.contains("wider than their node"), "{}", r.detail);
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
