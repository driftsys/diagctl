//! The source+SVG pair: finds the source file of a diagram SVG, walks a
//! directory for SVG files and asks git whether a source is tracked.
//!
//! This is a filesystem and repository concern, outside the `usvg` check
//! registry in `src/checks/`: nothing here parses the SVG.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The extensions of a diagram source, in the order they are reported:
/// D2, draw.io and PlantUML.
pub const SOURCE_EXTENSIONS: [&str; 3] = ["d2", "drawio", "puml"];

/// Directory names a walk does not enter, besides hidden directories (a name
/// that starts with `.`, such as `.git`): build and dependency output.
const SKIPPED_DIRS: [&str; 2] = ["node_modules", "target"];

/// The directory that holds `file`: `.` for a bare file name.
pub fn parent(file: &Path) -> &Path {
    match file.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    }
}

/// Returns the source files of `svg`: the regular files in the same
/// directory whose name is the SVG's name with `.svg` replaced by one of
/// [`SOURCE_EXTENSIONS`], in that order. Names are compared exactly, also on
/// a case-insensitive filesystem, so `A.puml` is not the source of `a.svg`.
/// Each returned path is `svg` with its extension replaced.
///
/// `freshness` calls this to find the source to re-render.
pub fn sources(svg: &Path) -> io::Result<Vec<PathBuf>> {
    let Some(stem) = svg.file_stem() else {
        return Ok(Vec::new());
    };
    let mut names = HashSet::new();
    for entry in std::fs::read_dir(parent(svg))? {
        names.insert(entry?.file_name());
    }
    let mut found = Vec::new();
    for ext in SOURCE_EXTENSIONS {
        let mut name = stem.to_os_string();
        name.push(".");
        name.push(ext);
        let path = svg.with_extension(ext);
        if names.contains(&name) && path.is_file() {
            found.push(path);
        }
    }
    Ok(found)
}

/// True when `path` names an SVG file by its extension (`.svg`, lowercase).
pub fn is_svg(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "svg")
}

/// Returns every `.svg` file under `root`, sorted by path. Hidden
/// directories and the directories in [`SKIPPED_DIRS`] are not entered
/// (`root` itself always is), and neither are symbolic links to directories.
pub fn walk(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if !name.starts_with('.') && !SKIPPED_DIRS.contains(&name.as_ref()) {
                    dirs.push(path);
                }
            } else if is_svg(&path) && path.is_file() {
                found.push(path);
            }
        }
    }
    // Path order compares component by component, so it is the same on
    // every platform whatever the separator.
    found.sort();
    Ok(found)
}

/// Why git could not answer.
#[derive(Debug)]
pub enum GitError {
    /// The `git` command could not be started.
    NotFound(io::Error),
    /// The directory is not inside a git work tree.
    NotARepository,
    /// git ran and failed; holds its stderr.
    Failed(String),
}

impl GitError {
    /// The stable error code reported in the JSON envelope.
    pub fn code(&self) -> &'static str {
        match self {
            GitError::NotFound(_) => "git_not_found",
            GitError::NotARepository => "not_a_repository",
            GitError::Failed(_) => "git_failed",
        }
    }
}

impl std::fmt::Display for GitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GitError::NotFound(err) => write!(
                f,
                "cannot run git ({err}): source-committed needs the git command-line tool on PATH"
            ),
            GitError::NotARepository => write!(
                f,
                "not inside a git work tree: source-committed asks git whether the source is tracked"
            ),
            GitError::Failed(stderr) => write!(f, "git failed: {stderr}"),
        }
    }
}

/// Asks the `git` command whether files are tracked. The list of tracked
/// names is read once per directory.
#[derive(Default)]
pub struct Git {
    tracked: HashMap<PathBuf, HashSet<OsString>>,
}

/// A `git -C dir` command with English messages and default pathspec rules.
fn git(dir: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(dir).env("LC_ALL", "C");
    for var in [
        "GIT_LITERAL_PATHSPECS",
        "GIT_GLOB_PATHSPECS",
        "GIT_NOGLOB_PATHSPECS",
        "GIT_ICASE_PATHSPECS",
    ] {
        cmd.env_remove(var);
    }
    cmd
}

/// Runs `cmd` and returns its output, mapping a failure to [`GitError`].
/// `ok_codes` are exit codes that are answers, not failures.
fn run(mut cmd: Command, ok_codes: &[i32]) -> Result<std::process::Output, GitError> {
    let out = cmd.output().map_err(GitError::NotFound)?;
    if out.status.success() || out.status.code().is_some_and(|c| ok_codes.contains(&c)) {
        return Ok(out);
    }
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if stderr.contains("not a git repository") {
        Err(GitError::NotARepository)
    } else {
        Err(GitError::Failed(stderr))
    }
}

impl Git {
    /// Checks that the directory of `file` is in a git work tree and reads
    /// the names of the files git tracks there (those in the index, so a
    /// staged source counts as tracked).
    pub fn check_repository(&mut self, file: &Path) -> Result<(), GitError> {
        self.tracked_in(parent(file)).map(|_| ())
    }

    fn tracked_in(&mut self, dir: &Path) -> Result<&HashSet<OsString>, GitError> {
        if !self.tracked.contains_key(dir) {
            let mut cmd = git(dir);
            // `:(glob)*` matches the files directly in `dir`, not below it.
            cmd.args(["ls-files", "-z", "--cached", "--", ":(glob)*"]);
            let out = run(cmd, &[])?;
            let names = out
                .stdout
                .split(|&b| b == 0)
                .filter(|name| !name.is_empty())
                .map(|name| OsString::from(String::from_utf8_lossy(name).into_owned()))
                .collect();
            self.tracked.insert(dir.to_path_buf(), names);
        }
        Ok(&self.tracked[dir])
    }

    /// True when git tracks `file`.
    pub fn is_tracked(&mut self, file: &Path) -> Result<bool, GitError> {
        let name = file.file_name().unwrap_or_default().to_os_string();
        Ok(self.tracked_in(parent(file))?.contains(&name))
    }

    /// True when `file` is ignored by a `.gitignore` or exclude rule.
    pub fn is_ignored(&self, file: &Path) -> Result<bool, GitError> {
        let mut cmd = git(parent(file));
        cmd.args(["check-ignore", "-q", "--"])
            .arg(file.file_name().unwrap_or_default());
        // check-ignore exits 1 when the file is not ignored.
        Ok(run(cmd, &[1])?.status.success())
    }
}

#[cfg(test)]
mod tests {
    use super::{is_svg, parent};
    use std::path::Path;

    #[test]
    fn parent_of_a_bare_name_is_the_current_directory() {
        assert_eq!(parent(Path::new("a.svg")), Path::new("."));
        assert_eq!(parent(Path::new("d/a.svg")), Path::new("d"));
    }

    #[test]
    fn only_lowercase_svg_is_an_svg() {
        assert!(is_svg(Path::new("d/a.svg")));
        assert!(!is_svg(Path::new("a.SVG")));
        assert!(!is_svg(Path::new("a.puml")));
        assert!(!is_svg(Path::new("svg")));
    }
}
