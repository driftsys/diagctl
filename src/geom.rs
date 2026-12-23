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
    /// Whether both boxes have the same bounds, apart from rounding.
    fn same_as(&self, o: &BBox) -> bool {
        let near = |a: f32, b: f32| (a - b).abs() < 0.01;
        near(self.x, o.x) && near(self.y, o.y) && near(self.w, o.w) && near(self.h, o.h)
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
use usvg::{Group, Node};

pub const BG_CANVAS_FRACTION: f32 = 0.95;
pub const NODE_FILL_FRACTION: f32 = 0.50;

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

/// Bounds of the content of `n` that paints something.
fn painted_bbox(n: &Node) -> Option<BBox> {
    match n {
        Node::Group(g) if g.opacity().get() > 0.0 => g
            .children()
            .iter()
            .filter_map(painted_bbox)
            .reduce(|a, b| a.union(&b)),
        Node::Path(p) if paints(p) => Some(rect_to_bbox(p.abs_bounding_box())),
        Node::Image(i) if i.is_visible() => Some(rect_to_bbox(i.abs_bounding_box())),
        Node::Text(t) => Some(rect_to_bbox(t.abs_bounding_box())),
        _ => None,
    }
}

/// Apply `f` to every Path under `n` that paints something (recursing into
/// groups).
fn for_each_path(n: &Node, f: &mut impl FnMut(&usvg::Path)) {
    match n {
        Node::Path(p) if paints(p) => f(p),
        Node::Group(g) if g.opacity().get() > 0.0 => {
            for c in g.children() {
                for_each_path(c, f);
            }
        }
        _ => {}
    }
}

/// Descend through trivial single-child wrapper groups to the diagram "content" group.
fn content_group(root: &Group) -> &Group {
    let mut g = root;
    while g.children().len() == 1 {
        match &g.children()[0] {
            Node::Group(inner) => g = inner.as_ref(),
            _ => break,
        }
    }
    g
}

fn classify(unit: &Node, canvas_area: f32) -> Element {
    if let Node::Text(t) = unit {
        return Element {
            kind: Kind::Label,
            bbox: rect_to_bbox(t.abs_bounding_box()),
        };
    }
    let Some(bbox) = painted_bbox(unit) else {
        return Element {
            kind: Kind::Other,
            bbox: rect_to_bbox(unit.abs_bounding_box()),
        };
    };
    let mut max_filled = 0.0f32;
    let mut has_open_stroke = false;
    for_each_path(unit, &mut |p| {
        let a = rect_to_bbox(p.abs_bounding_box()).area();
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
    } else if bbox.area() > 0.0 && max_filled >= NODE_FILL_FRACTION * bbox.area() {
        Kind::Node
    } else if has_open_stroke {
        Kind::Edge
    } else {
        Kind::Other
    };
    Element { kind, bbox }
}

pub fn model(svg: &Svg) -> Vec<Element> {
    let size = svg.tree.size();
    let canvas_area = size.width() * size.height();
    let content = content_group(svg.tree.root());
    content
        .children()
        .iter()
        .map(|u| classify(u, canvas_area))
        .collect()
}

/// Boxes of the nodes. A box that is drawn twice at the same place with no text
/// inside it is left out: PlantUML draws each activation bar this way, and
/// messages, notes, frames and nested bars cross the bars on purpose. HTML
/// labels in a `<foreignObject>` are not seen.
pub fn nodes(svg: &Svg) -> Vec<BBox> {
    let nodes: Vec<BBox> = model(svg)
        .into_iter()
        .filter(|e| e.kind == Kind::Node)
        .map(|e| e.bbox)
        .collect();
    let twice = |n: &BBox| nodes.iter().filter(|o| n.same_as(o)).count() > 1;
    if !nodes.iter().any(twice) {
        return nodes;
    }
    // `svg.tree` has no text, because it is built without a font.
    let Ok(shaped) = crate::svg::shaped_tree(svg) else {
        return nodes;
    };
    let texts = text_boxes(shaped.root());
    nodes
        .iter()
        .filter(|n| !twice(n) || texts.iter().any(|t| n.contains(t)))
        .copied()
        .collect()
}

/// Bounds of every text under `g`.
pub fn text_boxes(g: &Group) -> Vec<BBox> {
    g.children()
        .iter()
        .flat_map(|n| match n {
            Node::Group(g) => text_boxes(g),
            Node::Text(t) => vec![rect_to_bbox(t.abs_bounding_box())],
            _ => Vec::new(),
        })
        .collect()
}

fn path_to_polyline(p: &usvg::Path) -> Vec<Point> {
    let t = p.abs_transform();
    let map = |x: f32, y: f32| -> Point {
        let mut pts = [usvg::tiny_skia_path::Point::from_xy(x, y)];
        t.map_points(&mut pts);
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
fn edge_polyline(unit: &Node) -> Option<Vec<Point>> {
    let mut best: Option<Vec<Point>> = None;
    let mut best_len = 0.0f32;
    for_each_path(unit, &mut |p| {
        if p.fill().is_none() && p.stroke().is_some() {
            let poly = path_to_polyline(p);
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
    let size = svg.tree.size();
    let canvas_area = size.width() * size.height();
    let content = content_group(svg.tree.root());
    let mut out = Vec::new();
    for u in content.children() {
        if classify(u, canvas_area).kind == Kind::Edge {
            if let Some(poly) = edge_polyline(u) {
                out.push(poly);
            }
        }
    }
    out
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
