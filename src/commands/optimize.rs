use crate::optimize;
use crate::output::{self, paint, Error, GREEN, RED};
use crate::parity::{self, Parity};
use crate::svg;
use serde::Serialize;
use serde_json::json;
use std::path::PathBuf;

/// The parity state of one file, as written in the JSON envelope.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Status {
    Pass,
    Fail,
}

/// The result for one file, as written in the JSON envelope.
#[derive(Serialize)]
struct Report {
    file: String,
    status: Status,
    /// The optimized bytes differ from the file.
    changed: bool,
    /// The optimized bytes were written to the file.
    written: bool,
    bytes_before: usize,
    bytes_after: usize,
    detail: String,
}

/// The last line of text output: "N files: P passed, F failed, C would
/// change" (without `--write`) or "..., W written" (with it), with "1 file"
/// in the singular.
fn summary_line(total: usize, failed: usize, changed: usize, write: bool) -> String {
    let files = if total == 1 {
        "1 file".to_string()
    } else {
        format!("{total} files")
    };
    let tail = if write { "written" } else { "would change" };
    format!(
        "{files}: {} passed, {failed} failed, {changed} {tail}\n",
        total - failed
    )
}

/// "2141 -> 1987 bytes (-154)".
fn sizes(before: usize, after: usize) -> String {
    format!(
        "{before} -> {after} bytes ({:+})",
        after as i64 - before as i64
    )
}

/// Optimizes each file in order and checks pixel parity between the file and
/// its optimized form. With `write`, a file is rewritten only when it changes
/// and parity holds. A file that cannot be read, parsed or written is
/// reported as an error and the other files are still processed. Exit code:
/// 2 if any error, otherwise 1 if parity failed for any file, otherwise 0. A
/// file that would change without `write` is not a failure
/// (docs/archive/decisions/2026-12-10-optimize-report-write-and-parity.md).
pub fn run(files: &[PathBuf], write: bool, json: bool) -> anyhow::Result<i32> {
    let mut reports = Vec::new();
    let mut errors = Vec::new();
    let mut text = String::new();
    for file in files {
        let name = file.display().to_string();
        let error = |code: &'static str, message: String| Error {
            code,
            message: format!("{name}: {message}"),
            file: Some(name.clone()),
        };
        let svg = match svg::load(file) {
            Ok(svg) => svg,
            Err(err) => {
                errors.push(error(err.code(), err.to_string()));
                continue;
            }
        };
        let out = match optimize::optimize(&svg.raw) {
            Ok(out) => out,
            Err(err) => {
                errors.push(error("parse_failed", err.to_string()));
                continue;
            }
        };
        let (before, after) = (svg.raw.len(), out.len());
        let changed = out != svg.raw;
        let parity = if changed {
            match parity::compare(&svg.raw, &out) {
                Ok(parity) => parity,
                Err(err) => {
                    errors.push(error("parse_failed", err.to_string()));
                    continue;
                }
            }
        } else {
            Parity::Identical
        };
        let (status, detail) = match parity {
            Parity::Identical if !changed => {
                (Status::Pass, format!("already optimized ({before} bytes)"))
            }
            Parity::Identical => (
                Status::Pass,
                format!("{}, pixels identical", sizes(before, after)),
            ),
            Parity::SizeDiffers => (
                Status::Fail,
                format!("{}, rendered size differs", sizes(before, after)),
            ),
            Parity::PixelsDiffer {
                scale,
                pixels,
                total,
            } => (
                Status::Fail,
                format!(
                    "{}, {pixels} of {total} pixels differ at {scale}x",
                    sizes(before, after)
                ),
            ),
            Parity::Unparsable(err) => (
                Status::Fail,
                format!(
                    "{}, optimized SVG does not parse: {err}",
                    sizes(before, after)
                ),
            ),
        };
        let mut written = false;
        if write && changed && status == Status::Pass {
            if let Err(err) = std::fs::write(file, &out) {
                errors.push(error("write_failed", err.to_string()));
                continue;
            }
            written = true;
        }
        let suffix = match (status, changed, write) {
            (_, false, _) => "",
            (Status::Fail, _, _) => ", not written",
            (Status::Pass, _, true) => ", written",
            (Status::Pass, _, false) => ", not written (use --write)",
        };
        let tag = match status {
            Status::Pass => paint("PASS", GREEN),
            Status::Fail => paint("FAIL", RED),
        };
        text.push_str(&format!("{tag}  {name}  {detail}{suffix}\n"));
        reports.push(Report {
            file: name,
            status,
            changed,
            written,
            bytes_before: before,
            bytes_after: after,
            detail: format!("{detail}{suffix}"),
        });
    }
    let failed = reports.iter().filter(|r| r.status == Status::Fail).count();
    let changed = reports
        .iter()
        .filter(|r| r.status == Status::Pass && r.changed)
        .count();
    let written = reports.iter().filter(|r| r.written).count();
    // No summary line when no file could be processed: "0 files" would read
    // as a clean result.
    if !reports.is_empty() {
        let count = if write { written } else { changed };
        text.push_str(&summary_line(reports.len(), failed, count, write));
    }
    let summary = json!({
        "files": reports.len(),
        "pass": reports.len() - failed,
        "fail": failed,
        "changed": changed,
        "written": written,
    });
    Ok(output::finish(
        "optimize",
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
    use super::{sizes, summary_line};

    #[test]
    fn summary_line_uses_singular_and_names_the_mode() {
        assert_eq!(
            summary_line(1, 0, 1, false),
            "1 file: 1 passed, 0 failed, 1 would change\n"
        );
        assert_eq!(
            summary_line(3, 1, 2, true),
            "3 files: 2 passed, 1 failed, 2 written\n"
        );
    }

    #[test]
    fn sizes_show_the_signed_difference() {
        assert_eq!(sizes(2141, 1987), "2141 -> 1987 bytes (-154)");
        assert_eq!(sizes(10, 11), "10 -> 11 bytes (+1)");
    }
}
