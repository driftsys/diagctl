use crate::scheme::{self, Scheme};
use std::borrow::Cow;
use std::path::Path;

pub struct Svg {
    pub raw: String,
    /// The file with its colours for `scheme`.
    pub tree: usvg::Tree,
    pub scheme: Scheme,
    /// The file with its dark colours, when both schemes are checked.
    pub dark_tree: Option<usvg::Tree>,
}

/// Why a file could not be loaded.
#[derive(Debug)]
pub enum LoadError {
    Read(std::io::Error),
    Parse(usvg::Error),
}

impl LoadError {
    /// The stable error code reported in the JSON envelope.
    pub fn code(&self) -> &'static str {
        match self {
            LoadError::Read(_) => "read_failed",
            LoadError::Parse(_) => "parse_failed",
        }
    }
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::Read(err) => err.fmt(f),
            LoadError::Parse(err) => err.fmt(f),
        }
    }
}

impl Svg {
    /// Names `scheme` in a result, unless only the light scheme is checked.
    pub fn scheme_note(&self, scheme: Scheme) -> &'static str {
        match scheme {
            Scheme::Dark => "in the dark scheme",
            Scheme::Light if self.dark_tree.is_some() => "in the light scheme",
            Scheme::Light => "",
        }
    }

    pub fn parse(raw: String) -> Result<Svg, LoadError> {
        let doc = parse_xml(&raw).map_err(|e| LoadError::Parse(usvg::Error::ParsingFailed(e)))?;
        let schemes = scheme::schemes(&raw, &doc);
        let tree = |scheme| {
            usvg::Tree::from_str(
                &mark_cells(scheme::resolve_colours(&raw, scheme)),
                &usvg::Options::default(),
            )
            .map_err(LoadError::Parse)
        };
        Ok(Svg {
            tree: tree(schemes[0])?,
            scheme: schemes[0],
            dark_tree: schemes.get(1).map(|s| tree(*s)).transpose()?,
            raw,
        })
    }

    /// The XML document of the file.
    pub fn doc(&self) -> roxmltree::Document<'_> {
        parse_xml(&self.raw).expect("load parsed the same text")
    }
}

/// The ids that `Svg::tree` gives to the group of a draw.io cell and to the path
/// of a line in draw.io or D2, and the id of the text that a draw.io export holds in
/// case the reader cannot show the HTML label.
pub const CELL_ID: &str = "diagctl-cell";
pub const LINE_ID: &str = "diagctl-line";
pub const FALLBACK_ID: &str = "diagctl-fallback";

/// Adds ids to the output of draw.io and D2, because usvg keeps no other attribute.
/// In draw.io, only the path of a line has `pointer-events="stroke"`. An element that has an id keeps
/// it and is not marked.
fn mark_cells(raw: Cow<'_, str>) -> Cow<'_, str> {
    let marks = ["data-cell-id", "\"connection", "<switch"];
    if !marks.iter().any(|m| raw.contains(m)) {
        return raw;
    }
    let Ok(doc) = parse_xml(&raw) else {
        return raw;
    };
    let mut ids: Vec<(usize, &str)> = doc
        .descendants()
        .filter(|n| !n.has_attribute("id"))
        .filter_map(|n| {
            let id = if n.has_attribute("data-cell-id") {
                CELL_ID
            } else if n.attribute("pointer-events") == Some("stroke")
                || n.attribute("class")
                    .is_some_and(|c| c.split_whitespace().any(|c| c == "connection"))
            {
                LINE_ID
            } else if n.has_tag_name("text") && n.parent().is_some_and(|p| p.has_tag_name("switch"))
            {
                FALLBACK_ID
            } else {
                return None;
            };
            let start = n.range().start;
            let name = raw[start..].find(|c: char| c.is_whitespace())?;
            Some((start + name, id))
        })
        .collect();
    // An entity that is used twice gives the same place twice.
    ids.sort_unstable();
    ids.dedup();
    let mut out = String::with_capacity(raw.len() + ids.len() * 20);
    let mut done = 0;
    for (at, id) in ids {
        out.push_str(&raw[done..at]);
        out.push_str(&format!(" id=\"{id}\""));
        done = at;
    }
    out.push_str(&raw[done..]);
    out.into()
}

/// Parses XML that can have a DOCTYPE, which draw.io and Inkscape write.
pub fn parse_xml(raw: &str) -> Result<roxmltree::Document<'_>, roxmltree::Error> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    roxmltree::Document::parse_with_options(raw, options)
}

pub fn load(path: &Path) -> Result<Svg, LoadError> {
    Svg::parse(std::fs::read_to_string(path).map_err(LoadError::Read)?)
}

/// DejaVu Sans (Bitstream Vera / DejaVu license) — a single deterministic metrics font
/// embedded so text shaping is identical on every platform. Attribution:
/// assets/fonts/LICENSE-DejaVu.txt.
const BUNDLED_FONT: &[u8] = include_bytes!("../assets/fonts/DejaVuSans.ttf");
const BUNDLED_FAMILY: &str = "DejaVu Sans";

/// Re-parse the SVG with a font DB containing exactly the bundled font, with every generic
/// family pointed at it and it set as the default family. Any `font-family` therefore
/// resolves to the bundled font, yielding deterministic, platform-identical text geometry.
///
/// The shared `load` path keeps its empty-font tree, so the checks that do not measure text
/// are unaffected.
pub fn shaped_tree(svg: &Svg) -> anyhow::Result<usvg::Tree> {
    Ok(usvg::Tree::from_str(&svg.raw, &bundled_font_options())?)
}

/// Like `shaped_tree`, but with the colours of the scheme and the draw.io cells
/// that `Svg::tree` has, so that nodes and lines can be told apart.
pub fn shaped_tree_with_cells(svg: &Svg) -> anyhow::Result<usvg::Tree> {
    let marked = mark_cells(scheme::resolve_colours(&svg.raw, svg.scheme));
    Ok(usvg::Tree::from_str(&marked, &bundled_font_options())?)
}

/// usvg options whose font DB holds only the bundled font, which every
/// `font-family` resolves to. Used by `label-overflow`, `min-font-size`,
/// the boxes of `geom` and the `optimize` pixel-parity check, so that text is shaped and rendered the same
/// way on every platform. Text without a size is 16 px, as in browsers.
pub fn bundled_font_options() -> usvg::Options<'static> {
    let mut opt = usvg::Options::default();
    {
        let db = opt.fontdb_mut();
        db.load_font_data(BUNDLED_FONT.to_vec());
        db.set_serif_family(BUNDLED_FAMILY);
        db.set_sans_serif_family(BUNDLED_FAMILY);
        db.set_monospace_family(BUNDLED_FAMILY);
        db.set_cursive_family(BUNDLED_FAMILY);
        db.set_fantasy_family(BUNDLED_FAMILY);
    }
    opt.font_family = BUNDLED_FAMILY.to_string();
    opt.font_size = 16.0;
    opt
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_reads_resolved_size_from_fixture() {
        let svg = load(Path::new("tests/fixtures/in-band.svg")).unwrap();
        let size = svg.tree.size();
        assert_eq!(size.width() as i32, 400);
        assert_eq!(size.height() as i32, 300);
        assert!(svg.raw.contains("viewBox"));
    }

    #[test]
    fn shaped_tree_gives_text_nonzero_bbox() {
        let svg = load(Path::new("tests/fixtures/label-fits.svg")).unwrap();
        let tree = shaped_tree(&svg).unwrap();

        fn any_text_shaped(g: &usvg::Group) -> bool {
            g.children().iter().any(|n| match n {
                usvg::Node::Group(gg) => any_text_shaped(gg),
                usvg::Node::Text(t) => t.abs_bounding_box().width() > 0.0,
                _ => false,
            })
        }

        assert!(
            any_text_shaped(tree.root()),
            "bundled font failed to shape text to a non-zero-width bbox"
        );
    }
}
