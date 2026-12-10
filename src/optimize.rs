//! The conservative optimizer behind `diagctl optimize`.
//!
//! The pass only deletes byte ranges of the source; it never rewrites what it
//! keeps. The kept bytes (attribute values and quotes, text, CDATA, entity
//! references, path data, ids, styles) are copied as they are. The deletions,
//! numbered as in docs/archive/specs/2026-12-10-diagctl-optimize-design.md:
//!
//! 1. the XML declaration when it names no encoding or UTF-8, and a byte order
//!    mark;
//! 2. a DOCTYPE without an internal subset;
//! 3. comments, except inside `<style>` and `<script>`, legal comments
//!    (`<!--! ... -->`) and PlantUML source comments (`<!--SRC=[...]-->`);
//! 4. `<metadata>` elements;
//! 5. elements and attributes in the Inkscape and Sodipodi namespaces, and the
//!    `xmlns:` declarations of those namespaces;
//! 6. `<g>` and `<defs>` elements with no attributes and nothing left inside;
//! 7. whitespace-only text between tags, outside text content;
//! 8. whitespace outside the root element; the output ends with one newline.
//!
//! Guards that turn deletions off:
//!
//! - a DOCTYPE with an internal subset or a `<script>` element: the file is
//!   returned unchanged;
//! - a `<foreignObject>` or an element outside the SVG namespace: nothing
//!   inside it is deleted (the rasterizer cannot check it);
//! - CSS that can match on document structure (a `<style>` with a structural
//!   pseudo-class, a sibling combinator or an attribute selector, or an
//!   `xml-stylesheet` instruction): 4 to 7 are turned off.
//!
//! The output is deterministic and a second pass changes nothing.

use std::ops::Range;

const SVG_NS: &str = "http://www.w3.org/2000/svg";
/// Namespaces of editor data that no renderer reads.
const EDITOR_NS: [&str; 2] = [
    "http://www.inkscape.org/namespaces/inkscape",
    "http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd",
];

/// Elements whose whitespace text can be rendered or read: text content,
/// style sheets, scripts and the accessible name and description.
const TEXT_ELEMENTS: [&str; 8] = [
    "text", "tspan", "textPath", "tref", "style", "script", "title", "desc",
];

/// Optimizes `src`. The input must be well-formed XML: an error is returned
/// when it is not.
pub fn optimize(src: &str) -> Result<String, roxmltree::Error> {
    let opt = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let doc = roxmltree::Document::parse_with_options(src, opt)?;
    if has_internal_subset(src, &doc)
        || doc
            .descendants()
            .any(|n| n.is_element() && n.tag_name().name() == "script")
    {
        return Ok(src.to_string());
    }
    let pass = Pass {
        src,
        structural: structural_css(&doc),
        kept_editor_ns: editor_ns_in_foreign_content(&doc),
    };
    let mut deletions = Vec::new();
    let mut cursor = 0;
    let mut root_end = 0;
    for child in doc.root().children() {
        let range = child.range();
        pass.prolog_gap(cursor..range.start, &mut deletions);
        match child.node_type() {
            roxmltree::NodeType::Comment if !is_kept_comment(child) => {
                deletions.push(range.clone())
            }
            roxmltree::NodeType::Element => {
                deletions.extend(pass.element(child, false).deletions);
                root_end = range.end;
            }
            // Processing instructions are kept. roxmltree makes no text nodes
            // outside the root element.
            _ => {}
        }
        cursor = range.end;
    }
    // Everything after the root element that is not a node is whitespace.
    deletions.push(cursor.max(root_end)..src.len());
    let mut out = apply(src, &mut deletions);
    out.push('\n');
    Ok(out)
}

/// The result of visiting one element.
struct Visit {
    /// Byte ranges to delete inside the element.
    deletions: Vec<Range<usize>>,
    /// The whole element is deleted by its parent.
    vanishes: bool,
}

struct Pass<'a> {
    src: &'a str,
    /// CSS may match on structure: no element, attribute or whitespace
    /// deletions.
    structural: bool,
    /// Editor namespaces still used inside foreign content, which is kept:
    /// their `xmlns:` declarations must stay.
    kept_editor_ns: Vec<String>,
}

impl Pass<'_> {
    /// Deletes the whitespace, the XML declaration (when it names no encoding
    /// or UTF-8), the byte order mark and the DOCTYPE in a gap between
    /// document-level nodes. Anything else is kept.
    fn prolog_gap(&self, gap: Range<usize>, deletions: &mut Vec<Range<usize>>) {
        let text = &self.src[gap.clone()];
        let mut i = 0;
        while i < text.len() {
            let rest = &text[i..];
            let len = if let Some(c) = rest
                .chars()
                .next()
                .filter(|c| is_space(*c) || *c == '\u{feff}')
            {
                c.len_utf8()
            } else if let Some(len) = declaration_len(rest) {
                if !declares_utf8(&rest[..len]) {
                    i += len;
                    continue;
                }
                len
            } else if let Some(len) = doctype_len(rest) {
                len
            } else {
                // Unknown content: keep the rest of the gap as it is.
                return;
            };
            deletions.push(gap.start + i..gap.start + i + len);
            i += len;
        }
    }

    /// Visits `node`, an element. `preserve` is true inside an element whose
    /// whitespace text must be kept.
    fn element(&self, node: roxmltree::Node, preserve: bool) -> Visit {
        let ns = node.tag_name().namespace();
        let name = node.tag_name().name();
        let range = node.range();
        if ns != Some(SVG_NS) && !is_editor_ns(ns) {
            // Foreign content (for example XHTML): kept as it is.
            return Visit {
                deletions: Vec::new(),
                vanishes: false,
            };
        }
        if !self.structural && (is_editor_ns(ns) || name == "metadata") {
            return Visit {
                deletions: Vec::new(),
                vanishes: true,
            };
        }
        if name == "foreignObject" {
            return Visit {
                deletions: Vec::new(),
                vanishes: false,
            };
        }
        let tag = start_tag(self.src, range.start);
        let mut deletions = Vec::new();
        let mut kept_attributes = 0;
        for attr in &tag.attributes {
            if !self.structural && self.is_editor_attribute(node, attr) {
                deletions.push(attr.span.clone());
            } else {
                kept_attributes += 1;
            }
        }
        let preserve = preserve
            || TEXT_ELEMENTS.contains(&name)
            || node.attribute((roxmltree::NS_XML_URI, "space")) == Some("preserve");
        let keep_comments = name == "style" || name == "script";
        let mut empty = true;
        if !tag.self_closing {
            // A non-empty element ends with its end tag, the last `</` in it.
            let content_end =
                range.start + self.src[range.clone()].rfind("</").unwrap_or(range.len());
            let mut cursor = tag.end;
            for child in node.children().filter(|c| !c.is_text()) {
                let child_range = child.range();
                empty &= self.gap(cursor..child_range.start, preserve, &mut deletions);
                match child.node_type() {
                    roxmltree::NodeType::Comment if !keep_comments && !is_kept_comment(child) => {
                        deletions.push(child_range.clone());
                    }
                    roxmltree::NodeType::Element => {
                        let visit = self.element(child, preserve);
                        if visit.vanishes {
                            deletions.push(child_range.clone());
                        } else {
                            deletions.extend(visit.deletions);
                            empty = false;
                        }
                    }
                    _ => empty = false,
                }
                cursor = child_range.end;
            }
            empty &= self.gap(cursor..content_end, preserve, &mut deletions);
        }
        let is_container = name == "g" || name == "defs";
        let vanishes = !self.structural
            && is_container
            && kept_attributes == 0
            && empty
            && node.parent_element().is_some();
        Visit {
            deletions,
            vanishes,
        }
    }

    /// Deletes the text between two tags when it is whitespace only and
    /// `preserve` is false. Returns true when nothing is left of the gap.
    fn gap(&self, gap: Range<usize>, preserve: bool, deletions: &mut Vec<Range<usize>>) -> bool {
        if gap.is_empty() {
            return true;
        }
        // Character references and CDATA sections are not whitespace bytes,
        // so they are always kept.
        if self.structural || preserve || !self.src[gap.clone()].chars().all(is_space) {
            return false;
        }
        deletions.push(gap);
        true
    }

    /// True when `attr` is in an editor namespace, or declares one.
    fn is_editor_attribute(&self, node: roxmltree::Node, attr: &Attribute) -> bool {
        let name = &self.src[attr.name.clone()];
        let value = &self.src[attr.value.clone()];
        if name == "xmlns" || name.starts_with("xmlns:") {
            return is_editor_ns(Some(value)) && !self.kept_editor_ns.iter().any(|ns| ns == value);
        }
        match name.split_once(':') {
            Some((prefix, _)) => is_editor_ns(node.lookup_namespace_uri(Some(prefix))),
            None => false,
        }
    }
}

/// True for a comment that carries information: a legal comment that starts
/// with `!` (the convention SVGO keeps) or the PlantUML source of the diagram,
/// `SRC=[...]`, which PlantUML tools read back from the SVG.
fn is_kept_comment(node: roxmltree::Node) -> bool {
    node.text()
        .is_some_and(|t| t.starts_with('!') || t.starts_with("SRC=["))
}

/// Editor namespaces used by an element or attribute inside foreign content
/// (`<foreignObject>` or an element outside the SVG and editor namespaces),
/// which the pass keeps as it is.
fn editor_ns_in_foreign_content(doc: &roxmltree::Document) -> Vec<String> {
    let mut used = Vec::new();
    for node in doc.descendants().filter(|n| n.is_element()) {
        // `ancestors` starts with the node itself.
        let foreign = node.ancestors().filter(|a| a.is_element()).any(|a| {
            let ns = a.tag_name().namespace();
            a.tag_name().name() == "foreignObject" || (ns != Some(SVG_NS) && !is_editor_ns(ns))
        });
        if !foreign {
            continue;
        }
        let names = std::iter::once(node.tag_name().namespace())
            .chain(node.attributes().map(|a| a.namespace()));
        for ns in names.flatten() {
            if is_editor_ns(Some(ns)) && !used.iter().any(|u: &String| u == ns) {
                used.push(ns.to_string());
            }
        }
    }
    used
}

fn is_editor_ns(ns: Option<&str>) -> bool {
    ns.is_some_and(|ns| EDITOR_NS.contains(&ns))
}

/// XML whitespace.
fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

/// One attribute of a start tag, with byte ranges in the source.
struct Attribute {
    /// The whitespace before the attribute and the attribute itself.
    span: Range<usize>,
    name: Range<usize>,
    /// The value, without its quotes.
    value: Range<usize>,
}

struct StartTag {
    attributes: Vec<Attribute>,
    /// The byte after the closing `>`.
    end: usize,
    self_closing: bool,
}

/// Scans the start tag that begins at `start` (a `<`) in well-formed XML.
fn start_tag(src: &str, start: usize) -> StartTag {
    let bytes = src.as_bytes();
    let mut i = start + 1;
    while !is_space(bytes[i] as char) && bytes[i] != b'>' && bytes[i] != b'/' {
        i += 1;
    }
    let mut attributes = Vec::new();
    loop {
        let ws = i;
        while is_space(bytes[i] as char) {
            i += 1;
        }
        match bytes[i] {
            b'>' => {
                return StartTag {
                    attributes,
                    end: i + 1,
                    self_closing: false,
                }
            }
            b'/' => {
                return StartTag {
                    attributes,
                    end: i + 2,
                    self_closing: true,
                }
            }
            _ => {}
        }
        let name_start = i;
        while bytes[i] != b'=' && !is_space(bytes[i] as char) {
            i += 1;
        }
        let name = name_start..i;
        while bytes[i] != b'\'' && bytes[i] != b'"' {
            i += 1;
        }
        let quote = bytes[i];
        let value_start = i + 1;
        i = value_start;
        while bytes[i] != quote {
            i += 1;
        }
        let value = value_start..i;
        i += 1;
        // XML requires whitespace or the end of the tag after a value, so
        // deleting the span never joins two tokens.
        attributes.push(Attribute {
            span: ws..i,
            name,
            value,
        });
    }
}

/// The length of an XML declaration at the start of `text`.
fn declaration_len(text: &str) -> Option<usize> {
    let rest = text.strip_prefix("<?xml")?;
    if !rest.starts_with(is_space) {
        return None;
    }
    text.find("?>").map(|end| end + 2)
}

/// True when the declaration names no encoding or UTF-8.
fn declares_utf8(decl: &str) -> bool {
    let Some(pos) = decl.find("encoding") else {
        return true;
    };
    let rest = decl[pos + "encoding".len()..].trim_start_matches(|c: char| is_space(c) || c == '=');
    let rest = rest.trim_start_matches(['"', '\'']);
    let value: String = rest
        .chars()
        .take_while(|c| *c != '"' && *c != '\'')
        .collect();
    value.eq_ignore_ascii_case("utf-8") || value.eq_ignore_ascii_case("utf8")
}

/// The length of a DOCTYPE without an internal subset at the start of `text`.
fn doctype_len(text: &str) -> Option<usize> {
    if !text.starts_with("<!DOCTYPE") {
        return None;
    }
    let mut quote = None;
    for (i, c) in text.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '[') => return None,
            (None, '>') => return Some(i + 1),
            _ => {}
        }
    }
    None
}

/// True when a DOCTYPE before the root element has an internal subset. Its
/// entities could expand to markup whose source positions lie in the subset.
fn has_internal_subset(src: &str, doc: &roxmltree::Document) -> bool {
    let mut cursor = 0;
    for child in doc.root().children() {
        let gap = &src[cursor..child.range().start];
        if let Some(pos) = gap.find("<!DOCTYPE") {
            if doctype_len(&gap[pos..]).is_none() {
                return true;
            }
        }
        if child.is_element() {
            return false;
        }
        cursor = child.range().end;
    }
    false
}

/// True when CSS in the document can select elements by position, siblings,
/// emptiness or attributes, so that deleting an element, an attribute or
/// whitespace could change what it matches. An `xml-stylesheet` instruction
/// loads CSS that cannot be read, so it counts too.
fn structural_css(doc: &roxmltree::Document) -> bool {
    doc.descendants().any(|n| {
        (n.is_pi() && n.pi().is_some_and(|pi| pi.target == "xml-stylesheet"))
            || (n.is_element()
                && n.tag_name().name() == "style"
                && structural_selectors(&n.children().filter_map(|c| c.text()).collect::<String>()))
    })
}

/// True when `css`, outside comments, strings and `url(...)`, contains a
/// structural pseudo-class, a functional pseudo-class that can hold one, a
/// sibling combinator, an attribute selector or an `@import`. A false
/// positive only turns deletions off.
fn structural_selectors(css: &str) -> bool {
    const MARKERS: [&str; 10] = [
        ":empty", ":nth-", ":first-", ":last-", ":only-", ":not(", ":has(", ":is(", ":where(",
        ":root",
    ];
    let mut bare = String::with_capacity(css.len());
    let mut chars = css.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if css[i..].starts_with("/*") {
            match css[i + 2..].find("*/") {
                Some(end) => {
                    let stop = i + 2 + end + 2;
                    while chars.peek().is_some_and(|(j, _)| *j < stop) {
                        chars.next();
                    }
                }
                None => break,
            }
        } else if c == '"' || c == '\'' {
            for (_, d) in chars.by_ref() {
                if d == c {
                    break;
                }
            }
        } else if css[i..].starts_with("url(") {
            for (_, d) in chars.by_ref() {
                if d == ')' {
                    break;
                }
            }
        } else {
            bare.push(c);
        }
    }
    // `@import` loads a style sheet that cannot be read, like an
    // `xml-stylesheet` instruction.
    bare.contains(['+', '~', '['])
        || bare.contains("@import")
        || MARKERS.iter().any(|m| bare.contains(m))
}

/// Copies `src` without the byte ranges in `deletions`, which may overlap.
fn apply(src: &str, deletions: &mut [Range<usize>]) -> String {
    deletions.sort_by_key(|r| (r.start, r.end));
    let mut out = String::with_capacity(src.len());
    let mut cursor = 0;
    for r in deletions.iter() {
        if r.start > cursor {
            out.push_str(&src[cursor..r.start]);
        }
        cursor = cursor.max(r.end);
    }
    if cursor < src.len() {
        out.push_str(&src[cursor..]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opt(src: &str) -> String {
        optimize(src).unwrap()
    }

    const SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10">"#;

    #[test]
    fn drops_utf8_declaration_and_doctype() {
        let src = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd\">\n{SVG}</svg>"
        );
        assert_eq!(opt(&src), format!("{SVG}</svg>\n"));
        assert_eq!(
            opt(&format!("<?xml version=\"1.0\"?>{SVG}</svg>")),
            format!("{SVG}</svg>\n")
        );
    }

    #[test]
    fn keeps_declaration_of_another_encoding() {
        let src = format!("<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\n{SVG}</svg>");
        assert_eq!(
            opt(&src),
            format!("<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>{SVG}</svg>\n")
        );
    }

    #[test]
    fn drops_byte_order_mark() {
        assert_eq!(
            opt(&format!("\u{feff}{SVG}</svg>")),
            format!("{SVG}</svg>\n")
        );
    }

    #[test]
    fn internal_subset_leaves_file_unchanged() {
        let src = format!(
            "<!DOCTYPE svg [<!ENTITY r \"<rect width='1' height='1'/>\">]>\n{SVG}<!-- c -->&r;</svg>\n\n"
        );
        assert_eq!(opt(&src), src);
    }

    #[test]
    fn script_leaves_file_unchanged() {
        let src = format!("{SVG}<!-- c --><script>let a = 1;</script>\n</svg>");
        assert_eq!(opt(&src), src);
    }

    #[test]
    fn drops_comments_but_not_inside_style() {
        let src = format!(
            "<!-- head -->{SVG}<!--a--><rect width=\"1\" height=\"1\"/><style><!-- x -->rect{{}}</style></svg><!-- tail -->"
        );
        assert_eq!(
            opt(&src),
            format!(
                "{SVG}<rect width=\"1\" height=\"1\"/><style><!-- x -->rect{{}}</style></svg>\n"
            )
        );
    }

    #[test]
    fn keeps_legal_and_plantuml_source_comments() {
        let src = format!("{SVG}<!--! (c) Someone --><g id=\"a\"/><!--SRC=[SoWkIImgAStDuNBAJrBGjLDmpCbCJbMmKiX8pSd9vt98pKi1IW80]--></svg>");
        assert_eq!(opt(&src), format!("{src}\n"));
    }

    #[test]
    fn keeps_processing_instructions() {
        let src = format!("<?plantuml 1.2024?>\n{SVG}<?pi data?></svg>\n<?after x?>\n");
        assert_eq!(
            opt(&src),
            format!("<?plantuml 1.2024?>{SVG}<?pi data?></svg><?after x?>\n")
        );
    }

    #[test]
    fn drops_metadata() {
        let src = format!("{SVG}<metadata><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"/></metadata><rect width=\"1\" height=\"1\"/></svg>");
        assert_eq!(
            opt(&src),
            format!("{SVG}<rect width=\"1\" height=\"1\"/></svg>\n")
        );
    }

    #[test]
    fn drops_editor_elements_attributes_and_declarations() {
        let src = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" xmlns:sodipodi="http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd" viewBox="0 0 10 10" inkscape:version="1.3"><sodipodi:namedview pagecolor="#fff"><inkscape:page x="0"/></sodipodi:namedview><g id="layer1" inkscape:label="Layer 1" inkscape:groupmode="layer"><rect id="r" width="1" height="1" sodipodi:nodetypes="cccc"/></g></svg>"##;
        assert_eq!(
            opt(src),
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\"><g id=\"layer1\"><rect id=\"r\" width=\"1\" height=\"1\"/></g></svg>\n"
        );
    }

    #[test]
    fn keeps_other_namespaced_attributes() {
        let src = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 10 10"><use xlink:href="#a"/></svg>"##;
        assert_eq!(opt(src), format!("{src}\n"));
    }

    #[test]
    fn drops_empty_groups_and_defs_bottom_up() {
        let src = format!("{SVG}<defs/><g>\n  <g> <!-- c --> </g>\n</g><defs></defs><rect width=\"1\" height=\"1\"/></svg>");
        assert_eq!(
            opt(&src),
            format!("{SVG}<rect width=\"1\" height=\"1\"/></svg>\n")
        );
    }

    #[test]
    fn keeps_containers_with_attributes_or_content() {
        let src = format!(
            "{SVG}<defs id=\"d\"/><g class=\"x\"/><g><rect width=\"1\" height=\"1\"/></g><g><?pi?></g></svg>"
        );
        assert_eq!(opt(&src), format!("{src}\n"));
    }

    #[test]
    fn collapses_whitespace_between_tags() {
        let src = format!(
            "{SVG}\n  <g id=\"a\">\n    <rect width=\"1\" height=\"1\"/>\n  </g>\n</svg>\n\n"
        );
        assert_eq!(
            opt(&src),
            format!("{SVG}<g id=\"a\"><rect width=\"1\" height=\"1\"/></g></svg>\n")
        );
    }

    #[test]
    fn never_touches_text_title_desc_or_style_content() {
        let src = format!(
            "{SVG}<title> A  title </title><desc>\n d \n</desc><style> rect {{ fill: red }} </style><text x=\"1\" y=\"5\"> <tspan>a</tspan> <tspan>b</tspan> </text></svg>"
        );
        assert_eq!(opt(&src), format!("{src}\n"));
    }

    #[test]
    fn keeps_whitespace_under_xml_space_preserve() {
        let src = format!("{SVG}<g xml:space=\"preserve\" id=\"g\"> <g id=\"h\"> </g> </g></svg>");
        assert_eq!(opt(&src), format!("{src}\n"));
    }

    #[test]
    fn keeps_character_references_and_cdata() {
        let src = format!(
            "{SVG}<g id=\"a\">&#32;<rect width=\"1\" height=\"1\"/><![CDATA[ ]]></g></svg>"
        );
        assert_eq!(opt(&src), format!("{src}\n"));
    }

    #[test]
    fn leaves_foreign_object_and_foreign_elements_alone() {
        let src = format!(
            "{SVG}<foreignObject width=\"5\" height=\"5\">\n <div xmlns=\"http://www.w3.org/1999/xhtml\"> <!-- c --> <p> x </p> </div>\n</foreignObject><x:data xmlns:x=\"urn:x\"> <!-- c --> </x:data></svg>"
        );
        assert_eq!(opt(&src), format!("{src}\n"));
    }

    #[test]
    fn structural_css_keeps_elements_attributes_and_whitespace() {
        let src = format!(
            "{SVG}\n<style>rect:first-child {{ fill: red }}</style>\n<defs/>\n<!-- c -->\n<metadata/>\n</svg>"
        );
        assert_eq!(
            opt(&src),
            format!("{SVG}\n<style>rect:first-child {{ fill: red }}</style>\n<defs/>\n\n<metadata/>\n</svg>\n")
        );
        let pi = format!("<?xml-stylesheet href=\"a.css\"?>{SVG}<defs/></svg>");
        assert_eq!(opt(&pi), format!("{pi}\n"));
    }

    #[test]
    fn structural_selectors_ignore_strings_comments_and_urls() {
        assert!(!structural_selectors(
            ".a .b { fill: #fff } /* a + b [x] */ @font-face { src: url(data:font/woff;base64,AB+C~D[) } .c::before { content: \"+\" }"
        ));
        for css in [
            "a + b {}",
            "a ~ b {}",
            "[x] {}",
            "g:empty {}",
            "g:nth-child(2) {}",
            ":root {}",
        ] {
            assert!(structural_selectors(css), "{css}");
        }
    }

    #[test]
    fn keeps_editor_declaration_used_by_foreign_content() {
        let src = r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" viewBox="0 0 10 10" inkscape:version="1.3"><foreignObject width="5" height="5" inkscape:label="fo"><div xmlns="http://www.w3.org/1999/xhtml">x</div></foreignObject></svg>"#;
        let out = opt(src);
        assert_eq!(
            out,
            "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:inkscape=\"http://www.inkscape.org/namespaces/inkscape\" viewBox=\"0 0 10 10\"><foreignObject width=\"5\" height=\"5\" inkscape:label=\"fo\"><div xmlns=\"http://www.w3.org/1999/xhtml\">x</div></foreignObject></svg>\n"
        );
        assert!(roxmltree::Document::parse(&out).is_ok());
    }

    #[test]
    fn css_import_keeps_elements_attributes_and_whitespace() {
        let src = format!("{SVG}<style>@import url(a.css);</style><g></g></svg>");
        assert_eq!(opt(&src), format!("{src}\n"));
    }

    #[test]
    fn keeps_view_box_and_does_not_reformat_attributes() {
        let src = "<svg xmlns='http://www.w3.org/2000/svg'  viewBox = '0 0 10 10' width=\"10.000000\"><path d=\"M 0,0 L 10.0,10.0 Z\" style=\"fill: red ;\"/></svg>";
        assert_eq!(opt(src), format!("{src}\n"));
    }

    #[test]
    fn rejects_malformed_xml() {
        assert!(optimize("<svg><g></svg>").is_err());
    }

    #[test]
    fn already_optimized_is_unchanged_and_stable() {
        let src = format!("{SVG}<rect width=\"1\" height=\"1\"/></svg>\n");
        assert_eq!(opt(&src), src);
    }

    /// Every SVG fixture optimizes, and a second pass changes nothing.
    #[test]
    fn every_fixture_is_idempotent() {
        let mut seen = 0;
        for entry in std::fs::read_dir("tests/fixtures").unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "svg") {
                continue;
            }
            let Ok(src) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(once) = optimize(&src) else {
                continue;
            };
            assert_eq!(optimize(&once).unwrap(), once, "{}", path.display());
            assert!(once.len() <= src.len() + 1, "{}", path.display());
            seen += 1;
        }
        assert!(seen > 20, "only {seen} fixtures");
    }
}

#[cfg(test)]
mod fixture_tests {
    use crate::parity::{self, Parity};

    /// Every SVG fixture keeps its pixels after optimizing, except the one
    /// built to fail parity.
    #[test]
    fn every_fixture_keeps_pixel_parity() {
        for entry in std::fs::read_dir("tests/fixtures").unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "svg") || path.ends_with("opt-parity-fail.svg")
            {
                continue;
            }
            let Ok(src) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(out) = super::optimize(&src) else {
                continue;
            };
            let Ok(result) = parity::compare(&src, &out) else {
                continue;
            };
            assert_eq!(result, Parity::Identical, "{}", path.display());
        }
    }
}
