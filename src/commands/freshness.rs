use crate::output::{self, paint, Error, GREEN, RED};
use crate::render::{self, printable, RenderError, Renderer};
use crate::{optimize, pair, svg};
use anstyle::{AnsiColor, Style};
use serde::Serialize;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

const YELLOW: Style = AnsiColor::Yellow.on_default();

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Status {
    Pass,
    Fail,
    /// The SVG has no source, so there is nothing to compare.
    Skip,
}

/// The result for one SVG, as written in the JSON envelope. The source and
/// the renderer are absent when the SVG was skipped, and `regenerate` is
/// present only for a stale SVG.
#[derive(Serialize)]
struct Report {
    file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    renderer: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    renderer_version: Option<String>,
    status: Status,
    detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    regenerate: Option<String>,
}

/// The options that are passed to each renderer.
pub struct RenderArgs {
    pub d2: Vec<String>,
    pub drawio: Vec<String>,
    pub plantuml: Vec<String>,
}

impl RenderArgs {
    fn of(&self, renderer: Renderer) -> &[String] {
        match renderer {
            Renderer::D2 => &self.d2,
            Renderer::Drawio => &self.drawio,
            Renderer::Plantuml => &self.plantuml,
        }
    }
}

/// The state of an SVG compared with a new render of its source.
#[derive(Debug, PartialEq, Eq)]
enum Comparison {
    Fresh,
    /// The SVG matches its source once it is optimized.
    NotOptimized,
    Stale,
}

/// The root id of a draw.io export, which is random in each export.
fn random_id(text: &str) -> Result<Option<String>, roxmltree::Error> {
    let doc = svg::parse_xml(text)?;
    let id = doc.root_element().attribute("id").filter(|id| {
        id.starts_with("ge-svg-")
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    });
    Ok(id.map(str::to_string))
}

/// Compares `committed` with `rendered`, the optimized new render. Only equal
/// bytes are fresh.
fn compare(
    renderer: Renderer,
    committed: &str,
    rendered: &str,
) -> Result<Comparison, roxmltree::Error> {
    let mut rendered = rendered.to_string();
    if renderer == Renderer::Drawio {
        // Only the new render is changed. draw.io has just made its id at
        // random, so no label can hold it.
        if let (Some(old), Some(new)) = (random_id(committed)?, random_id(&rendered)?) {
            rendered = rendered.replace(&new, &old);
        }
    }
    Ok(if committed == rendered {
        Comparison::Fresh
    } else if optimize::optimize(committed)? == rendered {
        Comparison::NotOptimized
    } else {
        Comparison::Stale
    })
}

/// An operational error about one file: its code and its message.
type Failure = (&'static str, String);

fn render_failure(err: RenderError) -> Failure {
    (err.code(), err.to_string())
}

struct Freshness {
    args: RenderArgs,
    limit: Duration,
    /// The version of each renderer, asked once.
    versions: HashMap<Renderer, Result<String, Failure>>,
}

impl Freshness {
    /// Renders `source` again and compares the result with `file`.
    fn check(&mut self, file: &Path, source: &Path) -> Result<Report, Failure> {
        let renderer = Renderer::of(source).expect("pair::sources returns known extensions");
        let committed =
            std::fs::read_to_string(file).map_err(|err| ("read_failed", err.to_string()))?;
        let parse_failed = |err: roxmltree::Error| ("parse_failed", err.to_string());
        let doc = svg::parse_xml(&committed).map_err(parse_failed)?;
        let limit = self.limit;
        let args = self.args.of(renderer);
        let version = self
            .versions
            .entry(renderer)
            .or_insert_with(|| renderer.version(args, limit).map_err(render_failure))
            .clone()?;
        // Only D2 records its version. Another version can draw the same
        // source differently, so the comparison would say nothing.
        if let Some(by) = doc.root_element().attribute("data-d2-version") {
            let by = by.strip_prefix('v').unwrap_or(by);
            if renderer == Renderer::D2 && by != version {
                return Err((
                    "renderer_version_mismatch",
                    format!("rendered by d2 {by}, but d2 {version} is installed: install d2 {by}, or render the diagram again"),
                ));
            }
        }
        let program = renderer.program();
        let rendered = renderer
            .render(source, args, limit)
            .map_err(render_failure)?;
        let rendered = optimize::optimize(&rendered).map_err(|err| {
            (
                "renderer_failed",
                format!("{program} failed: its output is not one SVG: {err}"),
            )
        })?;
        let name = source.file_name().unwrap_or_default().to_string_lossy();
        let comparison = compare(renderer, &committed, &rendered).map_err(parse_failed)?;
        let (status, detail, regenerate) = match comparison {
            Comparison::Fresh => (
                Status::Pass,
                format!("matches {name} ({program} {version})"),
                None,
            ),
            Comparison::NotOptimized => (
                Status::Fail,
                format!("matches {name} ({program} {version}), but is not optimized"),
                Some(format!(
                    "diagctl optimize --write {}",
                    render::quote(&render::dotted(file.as_os_str()))
                )),
            ),
            Comparison::Stale => (
                Status::Fail,
                format!(
                    "differs from {name} rendered by {program} {version}; pass the options it was rendered with in {}",
                    renderer.args_option()
                ),
                Some(renderer.regenerate(source, args)),
            ),
        };
        Ok(Report {
            file: file.display().to_string(),
            source: Some(source.display().to_string()),
            renderer: Some(program),
            renderer_version: Some(version),
            status,
            detail,
            regenerate,
        })
    }
}

/// One SVG to compare. `named` is false when it was found in a directory.
struct Target {
    svg: PathBuf,
    named: bool,
}

/// Lists the SVG files to compare, each path once: an SVG as given, the SVG of a
/// source, and the SVG files under a directory.
fn collect(paths: &[PathBuf], errors: &mut Vec<Error>) -> Vec<Target> {
    let mut targets = Vec::new();
    for path in paths {
        let mut fail = |code, message| errors.push(file_error(path, code, message));
        match std::fs::metadata(path) {
            Err(err) => fail("read_failed", err.to_string()),
            Ok(meta) if meta.is_dir() => match pair::walk(path) {
                Ok(found) => {
                    targets.extend(found.into_iter().map(|svg| Target { svg, named: false }))
                }
                Err(err) => fail("read_failed", err.to_string()),
            },
            Ok(_) if pair::is_svg(path) => targets.push(Target {
                svg: path.clone(),
                named: true,
            }),
            Ok(_) if Renderer::of(path).is_some() => {
                let svg = path.with_extension("svg");
                if svg.is_file() {
                    targets.push(Target { svg, named: true });
                } else {
                    fail("no_svg", format!("no {} to compare with", svg.display()));
                }
            }
            Ok(_) => fail(
                "unsupported_file",
                "not an .svg, .d2, .drawio or .puml file".to_string(),
            ),
        }
    }
    // The named ones first, so that the order of the arguments does not decide
    // whether an SVG without a source is an error.
    targets.sort_by_key(|t| !t.named);
    let mut seen = HashSet::new();
    // An absolute path has no "." component: "a.svg" and "./a.svg" are one file.
    targets.retain(|t| seen.insert(std::path::absolute(&t.svg).unwrap_or_else(|_| t.svg.clone())));
    targets
}

fn file_error(file: &Path, code: &'static str, message: String) -> Error {
    let name = file.display().to_string();
    Error {
        code,
        message: printable(&format!("{name}: {message}")),
        file: Some(name),
    }
}

/// Renders the source of each SVG again, optimizes the result and compares it
/// with the SVG byte by byte. No file of the user is changed. A file that
/// cannot be compared is an error, and the other files are still compared; an
/// SVG without a source that was found in a directory is skipped. Exit code:
/// 2 if any error, otherwise 1 if any SVG is stale, otherwise 0. After a
/// signal such as Ctrl-C, nothing is reported and the exit code is 128 plus
/// the signal
/// (docs/archive/decisions/2026-12-25-freshness-compares-bytes.md).
pub fn run(
    paths: &[PathBuf],
    args: RenderArgs,
    limit: Duration,
    json: bool,
) -> anyhow::Result<i32> {
    let mut errors = Vec::new();
    let mut reports: Vec<Report> = Vec::new();
    let mut freshness = Freshness {
        args,
        limit,
        versions: HashMap::new(),
    };
    render::catch_signals();
    for Target { svg, named } in collect(paths, &mut errors) {
        let result = match pair::sources(&svg) {
            Err(err) => Err(("read_failed", err.to_string())),
            Ok(sources) => match sources.as_slice() {
                [source] => freshness.check(&svg, source),
                [] if named => Err(("no_source", "no source next to it".to_string())),
                [] => Ok(Report {
                    file: svg.display().to_string(),
                    source: None,
                    renderer: None,
                    renderer_version: None,
                    status: Status::Skip,
                    detail: "no source next to it".to_string(),
                    regenerate: None,
                }),
                many => Err((
                    "ambiguous_source",
                    format!("{} sources next to it: keep exactly one", many.len()),
                )),
            },
        };
        if let Some(signal) = render::interrupted() {
            return Ok(128 + signal);
        }
        match result {
            Ok(report) => reports.push(report),
            Err((code, message)) => errors.push(file_error(&svg, code, message)),
        }
    }
    let count = |status| reports.iter().filter(|r| r.status == status).count();
    let (fresh, stale, skipped) = (
        count(Status::Pass),
        count(Status::Fail),
        count(Status::Skip),
    );
    let mut text = String::new();
    for report in &reports {
        let tag = match report.status {
            Status::Pass => paint("PASS", GREEN),
            Status::Fail => paint("FAIL", RED),
            Status::Skip => paint("SKIP", YELLOW),
        };
        text.push_str(&format!(
            "{tag}  {}  {}\n",
            printable(&report.file),
            printable(&report.detail)
        ));
        if let Some(command) = &report.regenerate {
            text.push_str(&format!("      regenerate: {}\n", printable(command)));
        }
    }
    // As for `pair`: no summary line when errors left nothing to count.
    if !reports.is_empty() || errors.is_empty() {
        let files = if reports.len() == 1 { "file" } else { "files" };
        text.push_str(&format!(
            "{} {files}: {fresh} fresh, {stale} stale, {skipped} skipped\n",
            reports.len()
        ));
    }
    let summary = json!({
        "files": reports.len(),
        "pass": fresh,
        "fail": stale,
        "skip": skipped,
    });
    Ok(output::finish(
        "freshness",
        json,
        json!(reports),
        summary,
        &errors,
        &text,
        stale > 0,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawio(id: &str, body: &str) -> String {
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9" id="{id}"><style>#{id} {{ color: red }}</style>{body}</svg>"##
        )
    }

    #[test]
    fn random_drawio_id_is_not_compared() {
        let (a, b) = (
            drawio("ge-svg-a_-1", "<path d=\"M0 0\"/>"),
            drawio("ge-svg-Zz9", "<path d=\"M0 0\"/>"),
        );
        assert_eq!(
            compare(Renderer::Drawio, &a, &b).unwrap(),
            Comparison::Fresh
        );
        assert_eq!(compare(Renderer::D2, &a, &b).unwrap(), Comparison::Stale);
        let c = drawio("ge-svg-Zz9", "<path d=\"M0 1\"/>");
        assert_eq!(
            compare(Renderer::Drawio, &a, &c).unwrap(),
            Comparison::Stale
        );
    }

    /// A label that holds the id is part of the drawing.
    #[test]
    fn a_label_that_holds_the_id_is_compared() {
        let old = drawio("ge-svg-old", "<text>ge-svg-old</text>");
        for label in ["ge-svg-0", "ge-svg-other"] {
            let new = drawio("ge-svg-new", &format!("<text>{label}</text>"));
            assert_eq!(
                compare(Renderer::Drawio, &old, &new).unwrap(),
                Comparison::Stale
            );
        }
    }

    #[test]
    fn white_space_is_compared() {
        let (a, b) = (
            drawio("a", "<text>a  b</text>"),
            drawio("a", "<text>a b</text>"),
        );
        assert_eq!(compare(Renderer::D2, &a, &b).unwrap(), Comparison::Stale);
    }

    #[test]
    fn an_id_that_is_not_random_is_compared() {
        let (a, b) = (drawio("one", ""), drawio("two", ""));
        assert_eq!(
            compare(Renderer::Drawio, &a, &b).unwrap(),
            Comparison::Stale
        );
    }

    #[test]
    fn an_svg_that_is_only_not_optimized_is_reported_as_such() {
        let rendered = optimize::optimize(&drawio("ge-svg-a", "")).unwrap();
        let raw = format!("<!-- comment -->{}", drawio("ge-svg-b", ""));
        assert_eq!(
            compare(Renderer::Drawio, &raw, &rendered).unwrap(),
            Comparison::NotOptimized
        );
    }
}
