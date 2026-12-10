use crate::checks::Status;
use crate::output::{self, paint, Error, GREEN, RED};
use crate::pair::{self, Git, GitError, SOURCE_EXTENSIONS};
use serde::Serialize;
use serde_json::json;
use std::path::{Path, PathBuf};

/// The layer of both pair checks: repository conformance, like Layer 0.
const LAYER: u8 = 0;

/// One check result for one SVG, as written in the JSON envelope. The same
/// shape as a `check` result.
#[derive(Serialize)]
struct Report {
    file: String,
    check: &'static str,
    layer: u8,
    status: Status,
    detail: String,
}

/// The file name of `path`, for details.
fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// "a.d2, a.drawio or a.puml".
fn expected_sources(svg: &Path) -> String {
    let names: Vec<String> = SOURCE_EXTENSIONS
        .iter()
        .map(|ext| file_name(&svg.with_extension(ext)))
        .collect();
    let (last, rest) = names.split_last().expect("there are source extensions");
    format!("{} or {last}", rest.join(", "))
}

/// The `pair-naming` result: exactly one source next to the SVG.
fn pair_naming(svg: &Path, sources: &[PathBuf]) -> (Status, String) {
    match sources {
        [] => (
            Status::Fail,
            format!("no source next to it: expected {}", expected_sources(svg)),
        ),
        [source] => (Status::Pass, format!("source {}", file_name(source))),
        many => {
            let names: Vec<String> = many.iter().map(|s| file_name(s)).collect();
            (
                Status::Fail,
                format!(
                    "{} sources: {}; keep exactly one",
                    many.len(),
                    names.join(", ")
                ),
            )
        }
    }
}

/// The `source-committed` result: every source is tracked by git.
fn source_committed(git: &mut Git, sources: &[PathBuf]) -> Result<(Status, String), GitError> {
    if sources.is_empty() {
        return Ok((Status::Fail, "no source to check".to_string()));
    }
    let mut problems = Vec::new();
    for source in sources {
        if git.is_tracked(source)? {
            continue;
        }
        let name = file_name(source);
        problems.push(if git.is_ignored(source)? {
            format!("{name} is ignored by git; commit it with git add -f or change the ignore rule")
        } else {
            format!("{name} is not tracked by git; commit it")
        });
    }
    if problems.is_empty() {
        let names: Vec<String> = sources.iter().map(|s| file_name(s)).collect();
        let verb = if names.len() == 1 { "is" } else { "are" };
        Ok((
            Status::Pass,
            format!("{} {verb} tracked by git", names.join(", ")),
        ))
    } else {
        Ok((Status::Fail, problems.join("; ")))
    }
}

/// Lists the SVG files to check: a file argument as given, a directory
/// argument walked with [`pair::walk`]. An argument that cannot be read or is
/// a file without the `.svg` extension is an error.
fn collect(paths: &[PathBuf], errors: &mut Vec<Error>) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for path in paths {
        let name = path.display().to_string();
        let error = |code: &'static str, message: String| Error {
            code,
            message: format!("{name}: {message}"),
            file: Some(name.clone()),
        };
        match std::fs::metadata(path) {
            Err(err) => errors.push(error("read_failed", err.to_string())),
            Ok(meta) if meta.is_dir() => match pair::walk(path) {
                Ok(found) => files.extend(found),
                Err(err) => errors.push(error("read_failed", err.to_string())),
            },
            Ok(_) if !pair::is_svg(path) => {
                errors.push(error("not_svg", "not an .svg file".to_string()))
            }
            Ok(_) => files.push(path.clone()),
        }
    }
    files
}

/// Runs `pair-naming` and `source-committed` on each SVG file, and on each
/// SVG file found under a directory argument. A path that cannot be read, a
/// file that is not an SVG and a file outside a git work tree are reported
/// as errors and the other files are still checked; when git cannot be run
/// at all, checking stops. Exit code: 2 if any error, otherwise 1 if any
/// check failed, otherwise 0.
pub fn run(paths: &[PathBuf], json: bool) -> anyhow::Result<i32> {
    let mut errors = Vec::new();
    let files = collect(paths, &mut errors);
    let many = paths.len() > 1 || paths.iter().any(|p| p.is_dir());
    let mut git = Git::default();
    let mut reports = Vec::new();
    let mut text = String::new();
    for file in &files {
        let name = file.display().to_string();
        let error = |code: &'static str, message: String| Error {
            code,
            message: format!("{name}: {message}"),
            file: Some(name.clone()),
        };
        let sources = match pair::sources(file) {
            Ok(sources) => sources,
            Err(err) => {
                errors.push(error("read_failed", err.to_string()));
                continue;
            }
        };
        let committed = git
            .check_repository(file)
            .and_then(|()| source_committed(&mut git, &sources));
        let committed = match committed {
            Ok(result) => result,
            Err(err @ GitError::NotFound(_)) => {
                errors.push(Error {
                    code: err.code(),
                    message: err.to_string(),
                    file: None,
                });
                break;
            }
            Err(err) => {
                errors.push(error(err.code(), err.to_string()));
                continue;
            }
        };
        if many {
            text.push_str(&format!("{name}\n"));
        }
        for (check, (status, detail)) in [
            ("pair-naming", pair_naming(file, &sources)),
            ("source-committed", committed),
        ] {
            let tag = match status {
                Status::Pass => paint("PASS", GREEN),
                Status::Fail => paint("FAIL", RED),
            };
            text.push_str(&format!("{tag}  [L{LAYER}] {check}  {detail}\n"));
            reports.push(Report {
                file: name.clone(),
                check,
                layer: LAYER,
                status,
                detail,
            });
        }
    }
    let failed = reports.iter().filter(|r| r.status == Status::Fail).count();
    // No summary line when nothing was checked because of errors: "0 checks"
    // would read as a clean result. A directory without SVG files gets one.
    if !reports.is_empty() || errors.is_empty() {
        text.push_str(&output::checks_summary_line(reports.len(), failed));
    }
    let summary = json!({
        "checks": reports.len(),
        "pass": reports.len() - failed,
        "fail": failed,
    });
    Ok(output::finish(
        "pair",
        json,
        json!(reports),
        summary,
        &errors,
        &text,
        failed > 0,
    ))
}

#[cfg(test)]
mod tests {
    use super::{expected_sources, pair_naming};
    use crate::checks::Status;
    use std::path::{Path, PathBuf};

    #[test]
    fn expected_sources_lists_every_extension() {
        assert_eq!(
            expected_sources(Path::new("d/flow.svg")),
            "flow.d2, flow.drawio or flow.puml"
        );
    }

    #[test]
    fn pair_naming_needs_exactly_one_source() {
        let svg = Path::new("a.svg");
        assert_eq!(pair_naming(svg, &[]).0, Status::Fail);
        assert_eq!(
            pair_naming(svg, &[PathBuf::from("a.puml")]),
            (Status::Pass, "source a.puml".to_string())
        );
        assert_eq!(
            pair_naming(svg, &[PathBuf::from("a.d2"), PathBuf::from("a.puml")]),
            (
                Status::Fail,
                "2 sources: a.d2, a.puml; keep exactly one".to_string()
            )
        );
    }
}
