//! Colour schemes: finds the schemes that an SVG allows, and replaces
//! `light-dark()` and `var()` by plain colours for one of them.
//!
//! `usvg` knows neither function: it reads such a fill as black and drops such
//! a stroke. draw.io writes both in its default SVG export.
//!
//! The replacement works on the text of the file. It ignores selectors,
//! `@supports` and `@media`, and it runs only for a file that contains
//! `light-dark(`.

use std::borrow::Cow;

/// A colour scheme of the CSS property `color-scheme`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Light,
    Dark,
}

/// The largest resolved text, in bytes. It stops properties that refer to each
/// other from growing without a limit.
const MAX_RESOLVED: usize = 64 << 20;

/// The schemes in which the colours of the file differ or are fixed: light
/// first, and dark only for a file that uses `light-dark()` and allows it with
/// `color-scheme` in the `style` attribute of the root.
pub fn schemes(raw: &str, doc: &roxmltree::Document) -> &'static [Scheme] {
    if !raw.contains("light-dark(") {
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

/// Replaces each `var()` by the value of its custom property, or by its
/// fallback, and each `light-dark()` by its colour for `scheme`.
pub fn resolve_colours(raw: &str, scheme: Scheme) -> Cow<'_, str> {
    if !raw.contains("light-dark(") {
        return raw.into();
    }
    let props = custom_properties(raw);
    let mut text = raw.to_string();
    // A value can hold another function, so repeat. The limit stops a
    // property that refers to itself.
    for _ in 0..8 {
        let vars = replace_function(&mut text, "var(", |args| {
            let (name, fallback) = match args.split_once(',') {
                Some((name, fallback)) => (name.trim(), Some(fallback.trim())),
                None => (args.trim(), None),
            };
            props
                .iter()
                .rev()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.as_str())
                .or(fallback)
                .map(str::to_string)
        });
        let colours = replace_function(&mut text, "light-dark(", |args| {
            let (light, dark) = split_top_comma(args)?;
            Some(match scheme {
                Scheme::Light => light.trim().to_string(),
                Scheme::Dark => dark.trim().to_string(),
            })
        });
        if !(vars || colours) || text.len() > MAX_RESOLVED {
            break;
        }
    }
    text.into()
}

/// The `--name: value` declarations of the file, in document order.
fn custom_properties(raw: &str) -> Vec<(String, String)> {
    let mut props = Vec::new();
    let mut rest = raw;
    while let Some(at) = rest.find("--") {
        let before = rest[..at].chars().next_back();
        let tail = &rest[at..];
        rest = &tail[2..];
        if !matches!(
            before,
            Some('{' | ';' | '"' | '\'') | Some(' ' | '\n' | '\t')
        ) {
            continue;
        }
        let name_len = tail
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .unwrap_or(tail.len());
        let Some(value) = tail[name_len..].trim_start().strip_prefix(':') else {
            continue;
        };
        let mut depth = 0u32;
        let end = value
            .find(|c: char| match c {
                '(' => {
                    depth += 1;
                    false
                }
                ')' if depth > 0 => {
                    depth -= 1;
                    false
                }
                ';' | '}' | '"' => depth == 0,
                _ => false,
            })
            .unwrap_or(value.len());
        props.push((
            tail[..name_len].to_string(),
            value[..end].trim().to_string(),
        ));
    }
    props
}

/// Replaces each call of the function `open` (such as `var(`) for which
/// `value` gives a replacement. Returns true when the text changed.
fn replace_function(text: &mut String, open: &str, value: impl Fn(&str) -> Option<String>) -> bool {
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    let mut changed = false;
    while let Some(at) = rest.find(open) {
        let args_start = at + open.len();
        let mut depth = 1u32;
        let close = rest[args_start..].find(|c: char| {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            depth == 0
        });
        let replacement = close.and_then(|len| value(&rest[args_start..args_start + len]));
        match (close, replacement) {
            (Some(len), Some(new)) => {
                out.push_str(&rest[..at]);
                out.push_str(&new);
                rest = &rest[args_start + len + 1..];
                changed = true;
            }
            _ => {
                out.push_str(&rest[..args_start]);
                rest = &rest[args_start..];
            }
        }
    }
    out.push_str(rest);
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

    #[test]
    fn colours_are_resolved_for_each_scheme() {
        // (text, light, dark)
        for (text, light, dark) in [
            (
                "stroke: light-dark(rgb(0, 0, 0), rgb(255, 255, 255));",
                "stroke: rgb(0, 0, 0);",
                "stroke: rgb(255, 255, 255);",
            ),
            (
                "<style>#a { --bg: light-dark(#ffffff, var(--d, #121212)); }</style><r style=\"fill: var(--bg, #ff0000)\"/>",
                "<style>#a { --bg: #ffffff; }</style><r style=\"fill: #ffffff\"/>",
                "<style>#a { --bg: #121212; }</style><r style=\"fill: #121212\"/>",
            ),
            (
                "fill: var(--none, light-dark(#aaa, #bbb))",
                "fill: #aaa",
                "fill: #bbb",
            ),
            // Nothing to use: the call stays.
            (
                "a: var(--none); b: light-dark(#aaa, #bbb)",
                "a: var(--none); b: #aaa",
                "a: var(--none); b: #bbb",
            ),
            (
                "a: light-dark(#aaa); b: light-dark(#a, #b, #c); c: light-dark(#a",
                "a: light-dark(#aaa); b: light-dark(#a, #b, #c); c: light-dark(#a",
                "a: light-dark(#aaa); b: light-dark(#a, #b, #c); c: light-dark(#a",
            ),
        ] {
            assert_eq!(resolve_colours(text, Scheme::Light), light);
            assert_eq!(resolve_colours(text, Scheme::Dark), dark);
        }
    }

    #[test]
    fn the_last_declaration_is_used() {
        assert_eq!(
            resolve_colours(
                "a{--c:#111}b{--c:#222}c{d:var(--c);e:light-dark(#1,#2)}",
                Scheme::Light
            ),
            "a{--c:#111}b{--c:#222}c{d:#222;e:#1}"
        );
    }

    #[test]
    fn a_property_that_refers_to_itself_ends() {
        let many = "var(--a) ".repeat(50);
        let text = format!("a{{--a: {many}; b: var(--a); c: light-dark(#1,#2)}}");
        assert!(resolve_colours(&text, Scheme::Light).contains("c: #1"));
    }

    #[test]
    fn a_file_without_light_dark_is_unchanged() {
        let text = "a{--c:#111; d:var(--c)}";
        assert!(matches!(resolve_colours(text, Scheme::Dark), Cow::Borrowed(t) if t == text));
    }

    #[test]
    fn the_root_names_the_schemes() {
        let of = |style: &str, fill: &str| {
            let raw = format!(r#"<svg style="{style}"><g fill="{fill}"/></svg>"#);
            schemes(&raw, &roxmltree::Document::parse(&raw).unwrap())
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
    }
}
