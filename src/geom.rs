//! Geometry foundation: classify a rendered SVG into nodes/edges/labels/background.

pub mod seg;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BBox {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl BBox {
    pub fn area(&self) -> f32 {
        self.w.max(0.0) * self.h.max(0.0)
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn intersection_area(&self, o: &BBox) -> f32 {
        let ox = (self.right().min(o.right()) - self.x.max(o.x)).max(0.0);
        let oy = (self.bottom().min(o.bottom()) - self.y.max(o.y)).max(0.0);
        ox * oy
    }
    pub fn intersects(&self, o: &BBox) -> bool {
        self.intersection_area(o) > 0.0
    }
    pub fn contains(&self, o: &BBox) -> bool {
        self.x <= o.x && self.y <= o.y && self.right() >= o.right() && self.bottom() >= o.bottom()
    }
    pub fn union(&self, o: &BBox) -> BBox {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        BBox {
            x,
            y,
            w: self.right().max(o.right()) - x,
            h: self.bottom().max(o.bottom()) - y,
        }
    }
    /// The common part, or `None` when it has no area.
    pub fn intersection(&self, o: &BBox) -> Option<BBox> {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        let (w, h) = (
            self.right().min(o.right()) - x,
            self.bottom().min(o.bottom()) - y,
        );
        (w > 0.0 && h > 0.0).then_some(BBox { x, y, w, h })
    }
    pub fn inset(&self, d: f32) -> BBox {
        BBox {
            x: self.x + d,
            y: self.y + d,
            w: self.w - 2.0 * d,
            h: self.h - 2.0 * d,
        }
    }
}

use crate::svg::Svg;
use seg::Point;
use usvg::tiny_skia_path::PathSegment;
use usvg::{Group, Node, Transform};

pub const BG_CANVAS_FRACTION: f32 = 0.95;
pub const NODE_FILL_FRACTION: f32 = 0.50;
/// A box without a label that is not wider or not higher than this is a
/// decoration. At its default scale, PlantUML draws activation bars 10 px wide and
/// dividers 3 px high.
pub const DECORATION_PX: f32 = 10.0;
const ROUNDING_PX: f32 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Node,
    Edge,
    Label,
    Background,
    Other,
}

#[derive(Debug, Clone)]
pub struct Element {
    pub kind: Kind,
    pub bbox: BBox,
}

/// The box of an element that paints nothing.
const NO_BOUNDS: BBox = BBox {
    x: 0.0,
    y: 0.0,
    w: 0.0,
    h: 0.0,
};

fn rect_to_bbox(r: usvg::Rect) -> BBox {
    BBox {
        x: r.x(),
        y: r.y(),
        w: r.width(),
        h: r.height(),
    }
}

/// Whether `p` is visible and has a fill or a stroke with an opacity above 0.
/// The opacity of gradient stops is not read.
pub fn paints(p: &usvg::Path) -> bool {
    p.is_visible()
        && (p.fill().is_some_and(|f| f.opacity().get() > 0.0)
            || p.stroke().is_some_and(|s| s.opacity().get() > 0.0))
}

// Below, `ts` is the absolute transform of the group that holds the element,
// added up from the group transforms. `abs_transform` and `abs_bounding_box`
// are not used: usvg 0.45 applies the transform of a `<use>` twice in both, and
// the placement of an `<image>` twice in `abs_bounding_box`.

pub fn path_bbox(p: &usvg::Path, ts: Transform) -> Option<BBox> {
    let bounds = if ts.has_skew() {
        p.data().clone().transform(ts)?.compute_tight_bounds()
    } else {
        p.bounding_box().transform(ts)
    };
    bounds.map(rect_to_bbox)
}

/// Whether `n` is an image, or a group that holds only an image.
fn is_image(n: &Node) -> bool {
    match n {
        Node::Image(_) => true,
        Node::Group(g) => matches!(g.children(), [only] if is_image(only)),
        _ => false,
    }
}

/// Bounds of the children of `g` that paint something. `ts` is the absolute
/// transform of `g` itself.
fn painted_union(g: &Group, ts: Transform) -> Option<BBox> {
    g.children()
        .iter()
        .filter_map(|c| painted_bbox(c, ts))
        .reduce(|a, b| a.union(&b))
}

/// Bounds of the content of `n` that paints something.
fn painted_bbox(n: &Node, ts: Transform) -> Option<BBox> {
    match n {
        Node::Group(g) if g.opacity().get() > 0.0 => {
            let ts = ts.pre_concat(g.transform());
            let mut bbox = painted_union(g, ts)?;
            // An image often shows only a part of its content: usvg adds a clip
            // for `preserveAspectRatio="… slice"`. Clips of shapes are ignored.
            let mut clip = g.clip_path().filter(|_| is_image(n));
            while let Some(c) = clip {
                let area = painted_union(c.root(), ts.pre_concat(c.transform()))?;
                bbox = bbox.intersection(&area)?;
                clip = c.clip_path();
            }
            Some(bbox)
        }
        Node::Path(p) if paints(p) => path_bbox(p, ts),
        Node::Image(i) if i.is_visible() => i.bounding_box().transform(ts).map(rect_to_bbox),
        Node::Text(t) => t.bounding_box().transform(ts).map(rect_to_bbox),
        _ => None,
    }
}

/// Apply `f` to every Path under `n` that paints something (recursing into
/// groups).
fn for_each_path(n: &Node, ts: Transform, f: &mut impl FnMut(&usvg::Path, Transform)) {
    match n {
        Node::Path(p) if paints(p) => f(p, ts),
        Node::Group(g) if g.opacity().get() > 0.0 => {
            let ts = ts.pre_concat(g.transform());
            for c in g.children() {
                for_each_path(c, ts, f);
            }
        }
        _ => {}
    }
}

/// Descend through trivial single-child wrapper groups to the diagram "content"
/// group. Returns it with its absolute transform.
fn content_group(root: &Group) -> (&Group, Transform) {
    let mut g = root;
    let mut ts = root.transform();
    while g.children().len() == 1 {
        match &g.children()[0] {
            Node::Group(inner) => g = inner.as_ref(),
            _ => break,
        }
        ts = ts.pre_concat(g.transform());
    }
    (g, ts)
}

/// One element of the drawing: its parts, each with the transform of the group
/// that holds it.
type Unit<'a> = Vec<(&'a Node, Transform)>;

fn classify(unit: &Unit, canvas_area: f32) -> Element {
    let Some(bbox) = unit
        .iter()
        .filter_map(|(n, ts)| painted_bbox(n, *ts))
        .reduce(|a, b| a.union(&b))
    else {
        return Element {
            kind: Kind::Other,
            bbox: NO_BOUNDS,
        };
    };
    if let [(Node::Text(_), _)] = unit[..] {
        return Element {
            kind: Kind::Label,
            bbox,
        };
    }
    let mut max_filled = 0.0f32;
    let mut has_open_stroke = false;
    for_each_unit_path(unit, &mut |p, ts| {
        let a = path_bbox(p, ts).map_or(0.0, |b| b.area());
        if p.fill().is_some() {
            if a > max_filled {
                max_filled = a;
            }
        } else if p.stroke().is_some() {
            has_open_stroke = true;
        }
    });
    let kind = if max_filled >= BG_CANVAS_FRACTION * canvas_area {
        Kind::Background
    } else if is_node(max_filled, &bbox) {
        Kind::Node
    } else if has_open_stroke {
        Kind::Edge
    } else {
        Kind::Other
    };
    Element { kind, bbox }
}

/// Whether an element with the box `bbox` is a node. `max_filled` is the area of
/// its largest filled shape.
fn is_node(max_filled: f32, bbox: &BBox) -> bool {
    bbox.area() > 0.0 && max_filled >= NODE_FILL_FRACTION * bbox.area()
}

fn for_each_unit_path(unit: &Unit, f: &mut impl FnMut(&usvg::Path, Transform)) {
    for (n, ts) in unit {
        for_each_path(n, *ts, f);
    }
}

/// The classified elements of the drawing.
fn units(svg: &Svg) -> Vec<(Unit<'_>, Element)> {
    let size = svg.tree.size();
    let canvas_area = size.width() * size.height();
    let root = svg.tree.root();
    if has_cell(root) {
        let mut out = Vec::new();
        collect_cells(root, Transform::default(), canvas_area, &mut out);
        // A box with other boxes on it is a container too.
        let boxes: Vec<BBox> = out
            .iter()
            .filter(|(_, e)| e.kind == Kind::Node)
            .map(|(_, e)| e.bbox)
            .collect();
        let holds = |a: &BBox| boxes.iter().any(|b| a.contains(b) && a != b);
        for (_, e) in &mut out {
            if e.kind == Kind::Node && holds(&e.bbox) {
                e.kind = Kind::Other;
            }
        }
        return out;
    }
    let (content, ts) = content_group(root);
    content
        .children()
        .iter()
        .map(|n| {
            let unit = vec![(n, ts)];
            let element = classify(&unit, canvas_area);
            (unit, element)
        })
        .collect()
}

fn is_cell(g: &Group) -> bool {
    g.id() == crate::svg::CELL_ID
}

fn has_cell(g: &Group) -> bool {
    is_cell(g)
        || g.children()
            .iter()
            .any(|n| matches!(n, Node::Group(g) if has_cell(g)))
}

/// Add the draw.io cells in `g` to `out`, and return the parts of `g` that belong
/// to no cell in it. A cell that holds other cells is a layer, a container or a
/// line with labels.
fn collect_cells<'a>(
    g: &'a Group,
    ts: Transform,
    canvas_area: f32,
    out: &mut Vec<(Unit<'a>, Element)>,
) -> Unit<'a> {
    let ts = ts.pre_concat(g.transform());
    let mut parts = Vec::new();
    for n in g.children() {
        let inner = match n {
            Node::Group(g) if g.opacity().get() > 0.0 && has_cell(g) => g,
            _ => {
                parts.push((n, ts));
                continue;
            }
        };
        let first = out.len();
        let own = collect_cells(inner, ts, canvas_area, out);
        if !is_cell(inner) {
            parts.extend(own);
            continue;
        }
        let mut element = classify(&own, canvas_area);
        let mut is_line = false;
        for_each_unit_path(&own, &mut |p, _| is_line |= p.id() == crate::svg::LINE_ID);
        if is_line {
            element.kind = Kind::Edge;
            out.truncate(first);
        } else if element.kind == Kind::Edge || out.len() > first {
            // An outline, or a container, which lines enter and cross on purpose.
            element.kind = Kind::Other;
        }
        out.push((own, element));
    }
    parts
}

pub fn model(svg: &Svg) -> Vec<Element> {
    units(svg).into_iter().map(|(_, e)| e).collect()
}

/// Boxes of the nodes, without decorations: a thin box in which no text lies, and
/// the boxes that `boxes_at_crossings` leaves out.
pub fn nodes(svg: &Svg) -> Vec<BBox> {
    without_unlabelled(svg, boxes_at_crossings(svg), is_thin)
}

/// Boxes on which lines may cross, such as a small junction dot. A box that is
/// drawn more than once at the same place is left out when no text lies wholly
/// inside it: PlantUML draws an activation bar this way (not with `!pragma teoz`),
/// and messages, notes, frames and nested bars cross the bars on purpose.
pub fn boxes_at_crossings(svg: &Svg) -> Vec<BBox> {
    let boxes: Vec<BBox> = model(svg)
        .into_iter()
        .filter(|e| e.kind == Kind::Node)
        .map(|e| e.bbox)
        .collect();
    let twice = |n: &BBox| boxes.iter().filter(|o| *o == n).count() > 1;
    without_unlabelled(svg, boxes.clone(), twice)
}

/// `boxes` without those that `leave_out` selects and in which no text lies wholly.
/// Text is measured with the bundled font, and HTML labels in a `<foreignObject>`
/// are not seen.
fn without_unlabelled(svg: &Svg, boxes: Vec<BBox>, leave_out: impl Fn(&BBox) -> bool) -> Vec<BBox> {
    if !boxes.iter().any(&leave_out) {
        return boxes;
    }
    // `svg.tree` has no text, because it is built without a font.
    let Ok(shaped) = crate::svg::shaped_tree(svg) else {
        return boxes;
    };
    let texts = text_boxes(shaped.root());
    boxes
        .into_iter()
        .filter(|n| !leave_out(n) || texts.iter().any(|t| n.contains(t)))
        .collect()
}

/// A label and the box of the node that it was drawn with.
#[derive(Debug, Clone, Copy)]
pub struct NodeLabel {
    pub width: LabelWidth,
    pub node: BBox,
}

#[derive(Debug, Clone, Copy)]
pub enum LabelWidth {
    /// The width that the file gives (`textLength`).
    Exact(f32),
    /// The width in the bundled font.
    Measured(f32),
}

/// The labels that lie on the box of their own node. `tree` comes from
/// `svg::shaped_tree_with_cells`. A label belongs to the box in the same draw.io
/// cell, or in the same top-level group of the drawing. Its position does not
/// decide, because the label of a line can lie on an unrelated node.
///
/// Left out are the labels of lines and decorations, labels that do not cross the
/// middle of their box or whose middle is above or below it, and rotated labels. When
/// the drawing has only one group, its shapes and labels count as separate elements.
pub fn node_labels(tree: &usvg::Tree) -> Vec<NodeLabel> {
    let canvas_area = tree.size().width() * tree.size().height();
    let root = tree.root();
    let mut units: Vec<Unit> = Vec::new();
    if has_cell(root) {
        let mut cells = Vec::new();
        collect_cells(root, Transform::default(), canvas_area, &mut cells);
        units.extend(cells.into_iter().map(|(unit, _)| unit));
    } else {
        let (content, ts) = content_group(root);
        units.extend(content.children().iter().map(|n| vec![(n, ts)]));
    }
    let mut out = Vec::new();
    for unit in &units {
        let Some(node) = node_without_text(unit, canvas_area) else {
            continue;
        };
        let middle = node.x + node.w / 2.0;
        for (n, ts) in unit {
            for_each_text(n, *ts, &mut |t, ts| {
                let Some(label) = t.bounding_box().transform(ts).map(rect_to_bbox) else {
                    return;
                };
                let height = label.y + label.h / 2.0;
                let on_node = (label.x..=label.right()).contains(&middle)
                    && (node.y..=node.bottom()).contains(&height);
                if !on_node || ts.has_skew() || t.id() == crate::svg::FALLBACK_ID {
                    return;
                }
                let spans: Vec<_> = t.chunks().iter().flat_map(|c| c.spans()).collect();
                // The box is not exact: usvg adds the space after the last letter too.
                let width = match spans[..] {
                    [span] => span.text_length(),
                    _ => None,
                }
                .map_or(LabelWidth::Measured(label.w), |w| {
                    LabelWidth::Exact(w * ts.get_scale().0)
                });
                out.push(NodeLabel { width, node });
            });
        }
    }
    out
}

/// The box of the shapes in `unit` when they are a node. The text does not count:
/// a label that is too long would make the box larger. A line is not a node, but an
/// arrowhead or the background of its label can look like one.
fn node_without_text(unit: &Unit, canvas_area: f32) -> Option<BBox> {
    let mut bbox: Option<BBox> = None;
    let mut max_filled = 0.0f32;
    let mut is_line = false;
    for_each_unit_path(unit, &mut |p, ts| {
        is_line |= p.id() == crate::svg::LINE_ID;
        if let Some(b) = path_bbox(p, ts) {
            bbox = Some(bbox.map_or(b, |a| a.union(&b)));
            if p.fill().is_some() {
                max_filled = max_filled.max(b.area());
            }
        }
    });
    bbox.filter(|b| {
        !is_line
            && max_filled < BG_CANVAS_FRACTION * canvas_area
            && is_node(max_filled, b)
            && !is_thin(b)
    })
}

fn is_thin(b: &BBox) -> bool {
    b.w.min(b.h) <= DECORATION_PX + ROUNDING_PX
}

/// Apply `f` to every visible text under `n`, with the transform of the group that
/// holds it.
fn for_each_text(n: &Node, ts: Transform, f: &mut impl FnMut(&usvg::Text, Transform)) {
    match n {
        Node::Text(t) => {
            let mut spans = t.chunks().iter().flat_map(|c| c.spans());
            if spans.any(|s| s.is_visible()) {
                f(t, ts);
            }
        }
        Node::Group(g) if g.opacity().get() > 0.0 => {
            let ts = ts.pre_concat(g.transform());
            for c in g.children() {
                for_each_text(c, ts, f);
            }
        }
        _ => {}
    }
}

/// Bounds of every visible text of the tree with the root group `root`.
pub fn text_boxes(root: &Group) -> Vec<BBox> {
    let mut out = Vec::new();
    for n in root.children() {
        for_each_text(n, root.transform(), &mut |t, ts| {
            out.extend(t.bounding_box().transform(ts).map(rect_to_bbox));
        });
    }
    out
}

fn path_to_polyline(p: &usvg::Path, ts: Transform) -> Vec<Point> {
    let map = |x: f32, y: f32| -> Point {
        let mut pts = [usvg::tiny_skia_path::Point::from_xy(x, y)];
        ts.map_points(&mut pts);
        Point::new(pts[0].x, pts[0].y)
    };
    let mut poly: Vec<Point> = Vec::new();
    let mut cur = Point::new(0.0, 0.0);
    for s in p.data().segments() {
        match s {
            PathSegment::MoveTo(pt) => {
                cur = map(pt.x, pt.y);
                poly.push(cur);
            }
            PathSegment::LineTo(pt) => {
                cur = map(pt.x, pt.y);
                poly.push(cur);
            }
            PathSegment::QuadTo(a, b) => {
                let (a, b) = (map(a.x, a.y), map(b.x, b.y));
                seg::flatten_quad(cur, a, b, &mut poly);
                cur = b;
            }
            PathSegment::CubicTo(a, b, c) => {
                let (a, b, c) = (map(a.x, a.y), map(b.x, b.y), map(c.x, c.y));
                seg::flatten_cubic(cur, a, b, c, &mut poly);
                cur = c;
            }
            PathSegment::Close => {}
        }
    }
    poly
}

fn polyline_length(poly: &[Point]) -> f32 {
    poly.windows(2)
        .map(|w| ((w[1].x - w[0].x).powi(2) + (w[1].y - w[0].y).powi(2)).sqrt())
        .sum()
}

/// The connector polyline of an edge unit: its longest `fill=none` stroke path.
fn edge_polyline(unit: &Unit) -> Option<Vec<Point>> {
    let mut best: Option<Vec<Point>> = None;
    let mut best_len = 0.0f32;
    for_each_unit_path(unit, &mut |p, ts| {
        if p.fill().is_none() && p.stroke().is_some() {
            let poly = path_to_polyline(p, ts);
            let len = polyline_length(&poly);
            if len > best_len {
                best_len = len;
                best = Some(poly);
            }
        }
    });
    best.filter(|poly| poly.len() >= 2)
}

/// Flattened absolute polylines for every classified edge unit.
pub fn edges(svg: &Svg) -> Vec<Vec<Point>> {
    units(svg)
        .iter()
        .filter(|(_, e)| e.kind == Kind::Edge)
        .filter_map(|(unit, _)| edge_polyline(unit))
        .collect()
}

#[cfg(test)]
mod model_tests {
    use super::*;
    use crate::svg::load;
    use std::path::Path;

    fn count(svg: &Svg, k: Kind) -> usize {
        model(svg).into_iter().filter(|e| e.kind == k).count()
    }

    #[test]
    fn d2_clean_has_two_nodes_and_background() {
        let svg = load(Path::new("tests/fixtures/d2-clean.svg")).unwrap();
        assert_eq!(count(&svg, Kind::Node), 2, "d2 node count");
        assert_eq!(count(&svg, Kind::Background), 1, "d2 background count");
        assert!(count(&svg, Kind::Edge) >= 1, "d2 should have an edge");
    }

    #[test]
    fn plantuml_clean_collapses_subrects_to_two_nodes() {
        let svg = load(Path::new("tests/fixtures/plantuml-clean.svg")).unwrap();
        // Each PlantUML node wraps several filled sub-rects; grouping must yield 2 nodes.
        assert_eq!(count(&svg, Kind::Node), 2, "plantuml node count");
    }

    #[test]
    fn overlap_fixture_has_two_nodes() {
        let svg = load(Path::new("tests/fixtures/overlap.svg")).unwrap();
        assert_eq!(count(&svg, Kind::Node), 2, "overlap node count");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(x: f32, y: f32, w: f32, h: f32) -> BBox {
        BBox { x, y, w, h }
    }

    #[test]
    fn overlapping_boxes_intersect() {
        let a = b(0.0, 0.0, 10.0, 10.0);
        let c = b(5.0, 5.0, 10.0, 10.0);
        assert!(a.intersects(&c));
        assert_eq!(a.intersection_area(&c), 25.0);
    }

    #[test]
    fn touching_edges_do_not_intersect() {
        let a = b(0.0, 0.0, 10.0, 10.0);
        let c = b(10.0, 0.0, 10.0, 10.0);
        assert!(!a.intersects(&c));
        assert_eq!(a.intersection_area(&c), 0.0);
    }

    #[test]
    fn containment_detected_one_way() {
        let outer = b(0.0, 0.0, 100.0, 100.0);
        let inner = b(10.0, 10.0, 20.0, 20.0);
        assert!(outer.contains(&inner));
        assert!(!inner.contains(&outer));
    }

    #[test]
    fn inset_shrinks_on_all_sides() {
        let a = b(0.0, 0.0, 10.0, 10.0).inset(1.0);
        assert_eq!(a, b(1.0, 1.0, 8.0, 8.0));
    }
}

#[cfg(test)]
mod edge_tests {
    use super::*;
    use crate::svg::load;
    use std::path::Path;

    #[test]
    fn cross_clean_extracts_four_edges() {
        let svg = load(Path::new("tests/fixtures/cross-clean.svg")).unwrap();
        let es = edges(&svg);
        assert_eq!(es.len(), 4, "cross-clean edge count");
        assert!(
            es.iter().all(|p| p.len() >= 2),
            "every edge polyline has >=2 points"
        );
    }

    #[test]
    fn crossing_fixture_extracts_two_edges() {
        let svg = load(Path::new("tests/fixtures/crossing.svg")).unwrap();
        assert_eq!(edges(&svg).len(), 2, "crossing edge count");
    }
}

#[cfg(test)]
mod place_tests {
    use super::*;

    /// An image that shows `body`, with definitions of a box `#b`, a line `#l`
    /// a `<use>` of the box, `#u`, and a wide group `#w`. The last box keeps `body` from being the
    /// only child, whose content would be measured one by one.
    fn svg(body: &str) -> Svg {
        Svg::parse(format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 600 400"><defs><rect id="b" width="100" height="60" fill="#eee"/><path id="l" d="M0 0L100 0" fill="none" stroke="#000"/><use id="u" xlink:href="#b" transform="translate(3 4)"/><g id="w"><rect width="100" height="60" fill="#eee"/><path d="M0 60L120 60" fill="none" stroke="#000"/></g></defs>{body}<rect x="580" y="380" width="20" height="20" fill="#eee"/></svg>"##
        ))
        .unwrap()
    }

    fn boxes(body: &str) -> Vec<[i32; 4]> {
        let round = |n: &BBox| [n.x, n.y, n.w, n.h].map(|v| v.round() as i32);
        let mut boxes: Vec<[i32; 4]> = nodes(&svg(body)).iter().map(round).collect();
        assert_eq!(boxes.pop(), Some([580, 380, 20, 20]));
        boxes
    }

    fn lines(body: &str) -> Vec<Vec<[i32; 2]>> {
        let round = |p: &Point| [p.x.round() as i32, p.y.round() as i32];
        edges(&svg(body))
            .iter()
            .map(|line| line.iter().map(round).collect())
            .collect()
    }

    #[test]
    fn a_transformed_use_is_at_its_displayed_place() {
        // (transform, box, line)
        let cases = [
            ("translate(60 10)", [60, 10, 100, 60], [[60, 10], [160, 10]]),
            (
                "translate(5 7) scale(2)",
                [5, 7, 200, 120],
                [[5, 7], [205, 7]],
            ),
            (
                "scale(2) translate(5 7)",
                [10, 14, 200, 120],
                [[10, 14], [210, 14]],
            ),
            (
                "translate(200 50) rotate(90)",
                [140, 50, 60, 100],
                [[200, 50], [200, 150]],
            ),
        ];
        for (ts, rect, line) in cases {
            let one = |id: &str| format!(r##"<use xlink:href="#{id}" transform="{ts}"/>"##);
            assert_eq!(boxes(&one("b")), [rect], "{ts}");
            assert_eq!(lines(&one("l")), [line], "{ts}");
        }
    }

    #[test]
    fn nested_transforms_are_combined_from_the_outside_in() {
        let nested = |id: &str| {
            format!(
                r##"<g transform="translate(5 7)"><g transform="scale(2)"><use xlink:href="#{id}" transform="translate(10 20)"/></g></g>"##
            )
        };
        assert_eq!(boxes(&nested("b")), [[25, 47, 200, 120]]);
        assert_eq!(lines(&nested("l")), [[[25, 47], [225, 47]]]);
        // A `<use>` of a `<use>`: (3 4) inside (10 20).
        assert_eq!(boxes(&nested("u")), [[31, 55, 200, 120]]);
    }

    #[test]
    fn the_transforms_of_groups_around_the_diagram_count() {
        let svg = Svg::parse(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="1000 1000 600 400"><g transform="translate(1005 1007)"><g transform="scale(2)"><rect width="100" height="60" fill="#eee"/><path d="M0 80L50 80" fill="none" stroke="#000"/></g></g></svg>"##
                .to_string(),
        )
        .unwrap();
        let expected = BBox {
            x: 5.0,
            y: 7.0,
            w: 200.0,
            h: 120.0,
        };
        assert_eq!(nodes(&svg), [expected]);
        assert_eq!(
            edges(&svg),
            [[Point::new(5.0, 167.0), Point::new(105.0, 167.0)]]
        );
    }

    #[test]
    fn the_fill_of_a_scaled_shape_is_compared_at_its_displayed_size() {
        // A filled box of 100 x 60 beside an open line that is four times as
        // wide: less than half of the group is filled, whatever its scale.
        for scale in ["0.5", "1"] {
            let body = format!(
                r##"<g transform="scale({scale})"><rect width="100" height="60" fill="#eee"/><path d="M0 60L400 60" fill="none" stroke="#000"/></g>"##
            );
            assert_eq!(boxes(&body), [[0i32; 4]; 0], "{scale}");
        }
        // Half the size, and more than half of the group is filled.
        let body = r##"<use xlink:href="#w" transform="scale(0.5)"/>"##;
        assert_eq!(boxes(body), [[0, 0, 60, 30]]);
    }

    #[test]
    fn a_rotated_shape_has_the_bounds_of_its_outline() {
        // A diamond of 100 x 100 turned by 45 degrees is a square of 70.7.
        let body =
            r##"<path d="M50 0L100 50L50 100L0 50Z" fill="#eee" transform="rotate(45 50 50)"/>"##;
        assert_eq!(boxes(body), [[15, 15, 71, 71]]);
        let body = r##"<circle cx="50" cy="50" r="50" fill="#eee" transform="rotate(45 50 50)"/>"##;
        assert_eq!(boxes(body), [[0, 0, 100, 100]]);
    }

    /// A group with a box of 100 x 60 at (20 20) and a 400 x 40 image.
    fn with_image(image: &str) -> String {
        const HREF: &str = "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHdpZHRoPSI0MDAiIGhlaWdodD0iNDAiPjxyZWN0IHdpZHRoPSI0MDAiIGhlaWdodD0iNDAiIGZpbGw9InJlZCIvPjwvc3ZnPg==";
        format!(
            r##"<g><rect x="20" y="20" width="100" height="60" fill="#eee"/><image {image} xlink:href="{HREF}"/></g>"##
        )
    }

    #[test]
    fn an_image_is_at_its_displayed_place() {
        // The image is 40 x 4 and sits in the middle of its 40 x 40 area.
        let body = with_image(r#"x="100" y="50" width="40" height="40""#);
        assert_eq!(boxes(&body), [[20, 20, 120, 60]]);
        let body = with_image(r#"width="40" height="40" transform="translate(110 50)""#);
        assert_eq!(boxes(&body), [[20, 20, 130, 60]]);
    }

    #[test]
    fn a_hidden_image_does_not_count() {
        let body = with_image(r#"x="100" y="50" width="40" height="40" visibility="hidden""#);
        assert_eq!(boxes(&body), [[20, 20, 100, 60]]);
    }

    #[test]
    fn a_sliced_image_ends_at_its_own_area() {
        // The image is 400 x 40, cut to 40 x 40 at each side in turn.
        for align in ["xMinYMin", "xMidYMid", "xMaxYMax"] {
            let slice = format!(r#"width="40" height="40" preserveAspectRatio="{align} slice""#);
            let body = with_image(&format!(r#"x="100" y="60" {slice}"#));
            assert_eq!(boxes(&body), [[20, 20, 120, 80]], "{align}");
            let body = with_image(&format!(r#"x="0" y="0" {slice}"#));
            assert_eq!(boxes(&body), [[0, 0, 120, 80]], "{align}");
            let body = with_image(&format!(r#"transform="translate(110 30)" {slice}"#));
            assert_eq!(boxes(&body), [[20, 20, 130, 60]], "{align}");
        }
        // 40 x 4 in a flat area of 40 x 2: cut at the top and the bottom.
        let slice = r#"width="40" height="2" preserveAspectRatio="xMidYMid slice""#;
        let body = with_image(&format!(r#"x="30" y="90" {slice}"#));
        assert_eq!(boxes(&body), [[20, 20, 100, 72]]);
        let body = with_image(&format!(r#"x="30" y="10" {slice}"#));
        assert_eq!(boxes(&body), [[20, 10, 100, 70]]);
    }

    #[test]
    fn an_image_ends_at_its_own_clip() {
        let clipped = |image: &str, clip: &str| {
            boxes(&format!(
                r##"<clipPath id="c">{clip}</clipPath>{}"##,
                with_image(&format!(r##"{image} clip-path="url(#c)""##))
            ))
        };
        let image = r#"x="100" y="30" width="400" height="40""#;
        let slice = r#"x="100" y="30" width="40" height="40" preserveAspectRatio="xMinYMin slice""#;
        let rect =
            |x: u32, width: u32| format!(r#"<rect x="{x}" y="30" width="{width}" height="40"/>"#);

        assert_eq!(clipped(image, &rect(100, 50)), [[20, 20, 130, 60]]);
        assert_eq!(clipped(slice, &rect(100, 10)), [[20, 20, 100, 60]]);
        // Two shapes, and a shape with its own transform.
        let two = rect(100, 10) + &rect(140, 10);
        assert_eq!(clipped(image, &two), [[20, 20, 130, 60]]);
        let moved = r#"<rect width="50" height="40" transform="translate(100 30)"/>"#;
        assert_eq!(clipped(image, moved), [[20, 20, 130, 60]]);
        // The clip hides the whole image.
        assert_eq!(clipped(slice, &rect(500, 10)), [[20, 20, 100, 60]]);
    }

    #[test]
    fn a_clip_that_has_a_clip_ends_at_both() {
        // The transform of the first clip does not move the second one.
        let shown = |second_x: u32| {
            boxes(&format!(
                r##"<clipPath id="d"><rect x="{second_x}" y="30" width="20" height="40"/></clipPath><clipPath id="c" transform="translate(100 0)" clip-path="url(#d)"><rect y="30" width="400" height="40"/></clipPath>{}"##,
                with_image(r##"x="100" y="30" width="400" height="40" clip-path="url(#c)""##)
            ))
        };
        assert_eq!(shown(120), [[20, 20, 120, 60]]);
        // Outside the first clip: the image is hidden.
        assert_eq!(shown(20), [[20, 20, 100, 60]]);
    }

    #[test]
    fn the_clip_of_a_shape_is_ignored() {
        let body = r##"<clipPath id="c"><rect width="50" height="60"/></clipPath><rect width="100" height="60" fill="#eee" clip-path="url(#c)"/>"##;
        assert_eq!(boxes(body), [[0, 0, 100, 60]]);
    }

    #[test]
    fn the_clip_of_an_image_has_its_own_transform() {
        let body = format!(
            r##"<clipPath id="c" transform="translate(100 30) scale(2)"><rect width="25" height="20"/></clipPath>{}"##,
            with_image(r##"x="100" y="30" width="400" height="40" clip-path="url(#c)""##)
        );
        assert_eq!(boxes(&body), [[20, 20, 130, 60]]);
        let body = format!(r#"<g transform="scale(2)">{body}</g>"#);
        assert_eq!(boxes(&body), [[40, 40, 260, 120]]);
    }

    #[test]
    fn a_shape_that_paints_nothing_is_no_node() {
        let body = r#"<rect width="100" height="60" fill="red" fill-opacity="0"/>"#;
        assert_eq!(boxes(body), [[0i32; 4]; 0]);
    }
}
