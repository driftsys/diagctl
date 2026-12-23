//! Colour schemes: finds the schemes that an SVG allows, and replaces
//! `light-dark()` and `var()` by plain colours for one of them.
//!
//! `usvg` knows neither function: it reads such a fill as black and drops such
//! a stroke. draw.io writes both in its default SVG export.
//!
//! Each attribute value and each `<style>` element is resolved on its own. A
//! custom property that an attribute uses comes from the `style` attribute of
//! the element or its nearest ancestor that declares it, then from the last
//! declaration in a `<style>` element. One that a `<style>` element uses comes
//! from the last declaration in a `<style>` element, then from the root.
//! Selectors, `@supports` and `@media` are ignored. A value written as an XML
//! entity, and a file without `light-dark()`, are left as they are.

use crate::svg::parse_xml;
use std::borrow::Cow;
use std::ops::Range;

/// A colour scheme of the CSS property `color-scheme`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Light,
    Dark,
}

/// How much longer one attribute value or `<style>` element can become, in
/// bytes. It stops properties that refer to each other.
const MAX_GROWTH: usize = 1 << 16;

/// The schemes to check: both when the file uses `light-dark()` and the
/// `color-scheme` in the `style` attribute of the root allows both.
pub fn schemes(raw: &str, doc: &roxmltree::Document) -> &'static [Scheme] {
    if !has_light_dark(raw) {
        return &[Scheme::Light];
    }
    let value = doc
        .root_element()
        .attribute("style")
        .into_iter()
        .flat_map(|s| s.split(';'))
        .filter_map(|decl| decl.split_once(':'))
        .filter(|(k, _)| k.trim().eq_ignore_ascii_case("color-scheme"))
        .map(|(_, v)| v.to_ascii_lowercase())
        .next_back()
        .unwrap_or_default();
    let has = |word: &str| value.split_whitespace().any(|t| t == word);
    match (has("light"), has("dark")) {
        (true, true) => &[Scheme::Light, Scheme::Dark],
        (false, true) => &[Scheme::Dark],
        _ => &[Scheme::Light],
    }
}

fn has_light_dark(raw: &str) -> bool {
    raw.to_ascii_lowercase().contains("light-dark(")
}

/// `raw` with the colours of `scheme` in place of `var()` and `light-dark()`.
pub fn resolve_colours(raw: &str, scheme: Scheme) -> Cow<'_, str> {
    if !has_light_dark(raw) {
        return raw.into();
    }
    let Ok(doc) = parse_xml(raw) else {
        return raw.into();
    };
    let elements = || doc.descendants().filter(|n| n.is_element());
    let is_sheet = |n: &roxmltree::Node| n.tag_name().name() == "style";
    let sheet_props: Vec<_> = elements()
        .filter(is_sheet)
        .flat_map(|n| custom_properties(&raw[n.range()]))
        .collect();

    let root_props = custom_properties(doc.root_element().attribute("style").unwrap_or(""));

    let mut parts: Vec<(Range<usize>, String)> = Vec::new();
    for node in elements() {
        if is_sheet(&node) {
            let text = resolve(&raw[node.range()], scheme, |name| {
                last(&sheet_props, name).or_else(|| last(&root_props, name))
            });
            parts.push((node.range(), text));
            continue;
        }
        for attr in node.attributes() {
            let value = &raw[attr.range_value()];
            if !value.contains('(') {
                continue;
            }
            let text = resolve(value, scheme, |name| {
                node.ancestors()
                    .filter_map(|n| n.attribute("style"))
                    .find_map(|style| last(&custom_properties(style), name))
                    .or_else(|| last(&sheet_props, name))
            });
            parts.push((attr.range_value(), text));
        }
    }
    parts.sort_by_key(|(range, _)| range.start);

    let mut out = String::with_capacity(raw.len());
    let mut done = 0;
    for (range, text) in parts {
        // An entity that is used twice gives the same range twice.
        if range.start < done {
            continue;
        }
        out.push_str(&raw[done..range.start]);
        out.push_str(&text);
        done = range.end;
    }
    out.push_str(&raw[done..]);
    out.into()
}

/// The value of the last declaration of `name`.
fn last(props: &[(String, String)], name: &str) -> Option<String> {
    let found = props.iter().rev().find(|(n, _)| n == name);
    found.map(|(_, value)| value.clone())
}

/// Replaces each `var()` in `text` by the value that `property` gives, or by
/// its fallback, and each `light-dark()` by its colour for `scheme`.
fn resolve(text: &str, scheme: Scheme, property: impl Fn(&str) -> Option<String>) -> String {
    let max = text.len() + MAX_GROWTH;
    let mut text = text.to_string();
    // A value can hold another function, so repeat. The limit stops a
    // property that refers to itself.
    for _ in 0..8 {
        let vars = replace_function(&mut text, max, "var(", |args| {
            let (name, fallback) = match args.split_once(',') {
                Some((name, fallback)) => (name.trim(), Some(fallback.trim())),
                None => (args.trim(), None),
            };
            property(name).or(fallback.map(str::to_string))
        });
        let colours = replace_function(&mut text, max, "light-dark(", |args| {
            let (light, dark) = split_top_comma(args)?;
            Some(match scheme {
                Scheme::Light => light.trim().to_string(),
                Scheme::Dark => dark.trim().to_string(),
            })
        });
        if !(vars || colours) {
            break;
        }
    }
    text
}

/// The `--name: value` declarations in `css`, in order. A value with a quote or
/// with markup is left out, because it cannot be copied to another place.
fn custom_properties(css: &str) -> Vec<(String, String)> {
    let mut props = Vec::new();
    let mut from = 0;
    while let Some(at) = css[from..].find("--").map(|i| from + i) {
        from = at + 2;
        let before = css[..at].trim_end().chars().next_back();
        if !matches!(before, None | Some('{' | ';' | '}' | '/')) {
            continue;
        }
        let tail = &css[at..];
        let name_len = tail
            .find(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_'))
            .unwrap_or(tail.len());
        let Some(value) = tail[name_len..].trim_start().strip_prefix(':') else {
            continue;
        };
        let mut depth = 0u32;
        let end = value
            .find(|c: char| {
                match c {
                    '(' => depth += 1,
                    ')' => depth = depth.saturating_sub(1),
                    _ => {}
                }
                depth == 0 && matches!(c, ';' | '}')
            })
            .unwrap_or(value.len());
        let value = value[..end].trim();
        if !value.contains(['"', '\'', '<', '&']) {
            props.push((tail[..name_len].to_string(), value.to_string()));
        }
    }
    props
}

/// Replaces each call of the function `open` (such as `var(`) for which
/// `value` gives a replacement, while the text stays shorter than `max`.
/// Returns true when the text changed.
fn replace_function(
    text: &mut String,
    max: usize,
    open: &str,
    value: impl Fn(&str) -> Option<String>,
) -> bool {
    // The names of CSS functions ignore case. The length stays the same.
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    let mut changed = false;
    while let Some(at) = lower[done..].find(open).map(|i| done + i) {
        let start = at + open.len();
        let mut depth = 1u32;
        let end = text[start..].find(|c: char| {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            depth == 0
        });
        let Some(end) = end.map(|len| start + len) else {
            break;
        };
        let rest = text.len() - end;
        match value(&text[start..end]) {
            Some(new) if out.len() + (at - done) + new.len() + rest <= max => {
                out.push_str(&text[done..at]);
                out.push_str(&new);
                done = end + 1;
                changed = true;
            }
            _ => {
                out.push_str(&text[done..start]);
                done = start;
            }
        }
    }
    out.push_str(&text[done..]);
    *text = out;
    changed
}

/// Splits `a, b` at the one comma that is not inside parentheses.
fn split_top_comma(args: &str) -> Option<(&str, &str)> {
    let mut depth = 0u32;
    let mut commas = args.char_indices().filter(|(_, c)| {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        *c == ',' && depth == 0
    });
    let (at, _) = commas.next()?;
    if commas.next().is_some() {
        return None;
    }
    Some((&args[..at], &args[at + 1..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `body` in a root that uses `light-dark()`, resolved for `scheme`.
    fn resolved(body: &str, scheme: Scheme) -> String {
        let raw = format!(r##"<svg data-a="light-dark(1,2)">{body}</svg>"##);
        let out = resolve_colours(&raw, scheme).into_owned();
        parse_xml(&out).expect("the result is XML");
        let body = out.split_once('>').unwrap().1;
        body.strip_suffix("</svg>").unwrap().to_string()
    }

    #[test]
    fn colours_are_resolved_for_each_scheme() {
        // (text, light, dark)
        for (text, light, dark) in [
            (
                r##"<r style="stroke: light-dark(rgb(0, 0, 0), rgb(255, 255, 255));"/>"##,
                r##"<r style="stroke: rgb(0, 0, 0);"/>"##,
                r##"<r style="stroke: rgb(255, 255, 255);"/>"##,
            ),
            (
                r##"<style>#a { --bg: light-dark(#ffffff, var(--d, #121212)); }</style><r fill="var( --bg , red)"/>"##,
                r##"<style>#a { --bg: #ffffff; }</style><r fill="#ffffff"/>"##,
                r##"<style>#a { --bg: #121212; }</style><r fill="#121212"/>"##,
            ),
            (
                r##"<r fill="var(--none, LIGHT-DARK(#aaa, #bbb))"/>"##,
                r##"<r fill="#aaa"/>"##,
                r##"<r fill="#bbb"/>"##,
            ),
            (
                r##"<r a="light-dark(light-dark(#1,#2),#3,#4)"/>"##,
                r##"<r a="light-dark(#1,#3,#4)"/>"##,
                r##"<r a="light-dark(#2,#3,#4)"/>"##,
            ),
            // Nothing to use: the call stays.
            (
                r##"<r a="var(--none)" b="light-dark(#a)" c="light-dark(#a, #b, #c)" d="light-dark(#a"/>"##,
                r##"<r a="var(--none)" b="light-dark(#a)" c="light-dark(#a, #b, #c)" d="light-dark(#a"/>"##,
                r##"<r a="var(--none)" b="light-dark(#a)" c="light-dark(#a, #b, #c)" d="light-dark(#a"/>"##,
            ),
        ] {
            assert_eq!(resolved(text, Scheme::Light), light);
            assert_eq!(resolved(text, Scheme::Dark), dark);
        }
    }

    #[test]
    fn a_property_comes_from_the_nearest_element_then_the_last_rule() {
        for (body, want) in [
            // An unrelated element does not count.
            (
                r##"<style>r{--c:#1}</style><r fill="var(--c)"/><g style="--c:#2"/>"##,
                "#1",
            ),
            (
                r##"<g style="--c:#1"><g style="--c:#2"><r fill="var(--c)"/></g></g>"##,
                "#2",
            ),
            (
                r##"<g style="--c:#1"><r style="--c:#3" fill="var(--c)"/></g>"##,
                "#3",
            ),
            (
                r##"<style>a{--c:#1}b{--c:#2}</style><r fill="var(--c)"/>"##,
                "#2",
            ),
            (
                r##"<style>a{--my_c:(;)}</style><r fill="var(--my_c)"/>"##,
                "(;)",
            ),
            // A `style` attribute comes before a rule.
            (
                r##"<style>r{--c:#1}</style><r style="--c:#2" fill="var(--c)"/>"##,
                "#2",
            ),
            (
                r##"<style>r{--c:#1}</style><g style="--c:#2"><r fill="var(--c)"/></g>"##,
                "#2",
            ),
            // Not a declaration, or a value that cannot be copied.
            (
                r##"<style>a{--c:"a"}</style><r fill="var(--c, #4)"/>"##,
                "#4",
            ),
            (
                r##"<style>a{--c:a&amp;b}</style><r fill="var(--c, #4)"/>"##,
                "#4",
            ),
            (
                r##"<style>a{--c:<![CDATA[1]]>}</style><r fill="var(--c, #4)"/>"##,
                "#4",
            ),
            (
                r##"<style>a{b:x--c:#1}</style><r fill="var(--c, #4)"/>"##,
                "#4",
            ),
            (r##"<g style="--c:'a'"><r fill="var(--c, #4)"/></g>"##, "#4"),
        ] {
            let out = resolved(body, Scheme::Light);
            assert!(out.contains(&format!(r#"fill="{want}""#)), "{body}: {out}");
        }
    }

    #[test]
    fn a_style_element_uses_its_rules_then_the_root() {
        for (rule, want) in [
            ("a{--c:#1} r{fill:var(--c)}", "fill:#1"),
            ("r{fill:var(--c, #4)}", "fill:#2"),
            ("r{fill:var(--d, #4)}", "fill:#4"),
        ] {
            let raw = format!(
                r##"<svg style="--c:#2" fill="light-dark(1,2)"><style>{rule}</style></svg>"##
            );
            let out = resolve_colours(&raw, Scheme::Light);
            assert!(out.contains(want), "{rule}: {out}");
        }
    }

    #[test]
    fn an_entity_that_is_used_twice_is_kept() {
        let raw =
            r##"<!DOCTYPE svg [<!ENTITY e "<r fill='light-dark(#1,#2)'/>">]><svg>&e;&e;</svg>"##;
        let out = resolve_colours(raw, Scheme::Dark);
        assert!(out.ends_with("<svg>&e;&e;</svg>"), "{out}");
    }

    #[test]
    fn a_long_value_is_resolved() {
        let long = "1 ".repeat(5000);
        let body = format!(r##"<style>a{{--a:{long}}}</style><r d="var(--a)"/>"##);
        assert!(!resolved(&body, Scheme::Light).contains("var("));
    }

    #[test]
    fn a_call_ends_in_its_own_value() {
        for body in [
            "<r style='--c:#111'/><r/>",
            r##"<text>var(</text><path stroke="red"/><text>a, b)</text>"##,
            r##"<r a="light-dark("/><r b="1,2)"/>"##,
            "<text>light-dark(#1, #2)</text>",
        ] {
            assert_eq!(resolved(body, Scheme::Dark), body);
        }
    }

    #[test]
    fn nested_calls_are_resolved_up_to_eight_times() {
        let chain = |n: usize| {
            let props: String = (0..n)
                .map(|i| format!("--p{i}:var(--p{});", i + 1))
                .collect();
            let body = format!(r##"<style>a{{{props}--p{n}:#1}}</style><r fill="var(--p0)"/>"##);
            resolved(&body, Scheme::Light).contains(r##"fill="#1""##)
        };
        assert!(chain(7));
        assert!(!chain(8));
    }

    #[test]
    fn properties_that_refer_to_themselves_stay_small() {
        let many = "var(--a) ".repeat(50);
        let body = format!(r##"<style>a{{--a: {many}}}</style><r fill="var(--a)"/>"##);
        let len = resolved(&body, Scheme::Light).len();
        assert!(
            (MAX_GROWTH..2 * MAX_GROWTH + 2 * body.len()).contains(&len),
            "{len}"
        );
    }

    #[test]
    fn a_file_without_light_dark_is_unchanged() {
        let raw = r##"<svg style="--c:#111" fill="var(--c)"/>"##;
        assert!(matches!(resolve_colours(raw, Scheme::Dark), Cow::Borrowed(t) if t == raw));
    }

    #[test]
    fn the_root_names_the_schemes() {
        let of = |style: &str, fill: &str| {
            let raw = format!(r##"<svg style="{style}"><g fill="{fill}"/></svg>"##);
            schemes(&raw, &parse_xml(&raw).unwrap())
        };
        let (light, dark) = (Scheme::Light, Scheme::Dark);
        for (style, want) in [
            ("", &[light][..]),
            ("color-scheme: light", &[light]),
            ("color-scheme: normal", &[light]),
            ("color-scheme: dark", &[dark]),
            ("color-scheme: only dark", &[dark]),
            ("color-scheme: light dark", &[light, dark]),
            ("fill: red; COLOR-SCHEME: Dark Light;", &[light, dark]),
            ("color-scheme: light dark; color-scheme: light", &[light]),
        ] {
            assert_eq!(of(style, "light-dark(#fff, #000)"), want, "{style}");
        }
        assert_eq!(of("color-scheme: dark", "#fff"), [light]);
        assert_eq!(of("color-scheme: dark", "LIGHT-DARK(#fff, #000)"), [dark]);
    }
}
