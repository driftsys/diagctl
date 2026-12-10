//! CLI tests of `diagctl pair`, on git repositories made in temporary
//! directories.

use assert_cmd::Command;
use predicates::str::contains;
use std::path::{Path, PathBuf};

/// Variables a git hook (such as the pre-push gate that runs this suite) can
/// set, which would point git at the wrong repository.
const GIT_VARS: [&str; 5] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_CEILING_DIRECTORIES",
];

/// A fresh, empty directory of its own for `test`, under `group`.
fn scratch(group: &str, test: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(group)
        .join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Runs git in `dir` and panics when it fails.
fn git(dir: &Path, args: &[&str]) {
    let mut cmd = std::process::Command::new("git");
    for var in GIT_VARS {
        cmd.env_remove(var);
    }
    let out = cmd
        .args([
            "-c",
            "user.email=t@t",
            "-c",
            "user.name=t",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A new git repository for `test`.
fn repo(test: &str) -> PathBuf {
    let dir = scratch("pair", test);
    git(&dir, &["init", "-q"]);
    dir
}

/// Writes each file (a path relative to `dir`, with `/`), creating its
/// directories.
fn write(dir: &Path, files: &[&str]) {
    for file in files {
        let path = dir.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "x\n").unwrap();
    }
}

/// Stages every file that is not ignored and commits it.
fn commit(dir: &Path) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", "files"]);
}

/// `diagctl` run in `dir`, without colour or inherited git variables.
fn diagctl(dir: &Path) -> Command {
    let mut cmd = Command::cargo_bin("diagctl").unwrap();
    cmd.current_dir(dir)
        .env_remove("CLICOLOR_FORCE")
        .env_remove("NO_COLOR");
    for var in GIT_VARS {
        cmd.env_remove(var);
    }
    cmd
}

fn stdout(dir: &Path, args: &[&str], code: i32) -> String {
    let out = diagctl(dir)
        .args(args)
        .assert()
        .code(code)
        .get_output()
        .clone();
    String::from_utf8(out.stdout).unwrap()
}

fn envelope(dir: &Path, args: &[&str], code: i32) -> serde_json::Value {
    let mut all = vec!["pair", "--json"];
    all.extend_from_slice(args);
    serde_json::from_str(&stdout(dir, &all, code)).unwrap()
}

/// A path relative to the test directory, as diagctl prints it.
fn shown(parts: &[&str]) -> String {
    parts.iter().collect::<PathBuf>().display().to_string()
}

#[test]
fn one_committed_source_passes() {
    let dir = repo("one_committed_source");
    write(&dir, &["a.svg", "a.puml"]);
    commit(&dir);
    assert_eq!(
        stdout(&dir, &["pair", "a.svg"], 0),
        "PASS  [L0] pair-naming  source a.puml\n\
         PASS  [L0] source-committed  a.puml is tracked by git\n\
         2 checks: 2 passed, 0 failed\n"
    );
}

#[test]
fn each_source_extension_is_found() {
    let dir = repo("each_extension");
    write(
        &dir,
        &[
            "a.svg",
            "a.d2",
            "b.svg",
            "b.drawio",
            "c.v2.svg",
            "c.v2.puml",
        ],
    );
    commit(&dir);
    let out = stdout(&dir, &["pair", "a.svg", "b.svg", "c.v2.svg"], 0);
    for detail in ["source a.d2", "source b.drawio", "source c.v2.puml"] {
        assert!(out.contains(detail), "{out}");
    }
}

#[test]
fn no_source_fails_both_checks() {
    let dir = repo("no_source");
    write(&dir, &["a.svg", "a.png", "b.puml"]);
    commit(&dir);
    assert_eq!(
        stdout(&dir, &["pair", "a.svg"], 1),
        "FAIL  [L0] pair-naming  no source next to it: expected a.d2, a.drawio or a.puml\n\
         FAIL  [L0] source-committed  no source to check\n\
         2 checks: 0 passed, 2 failed\n"
    );
}

#[test]
fn a_source_name_must_match_exactly() {
    // On a case-insensitive filesystem A.puml would open as a.puml; the
    // name is still not a match.
    let dir = repo("case_mismatch");
    write(&dir, &["a.svg", "A.puml", "a.PUML"]);
    commit(&dir);
    let out = stdout(&dir, &["pair", "a.svg"], 1);
    assert!(out.contains("FAIL  [L0] pair-naming  no source"), "{out}");
}

#[test]
fn two_sources_fail_pair_naming() {
    let dir = repo("two_sources");
    write(&dir, &["a.svg", "a.puml", "a.d2"]);
    commit(&dir);
    assert_eq!(
        stdout(&dir, &["pair", "a.svg"], 1),
        "FAIL  [L0] pair-naming  2 sources: a.d2, a.puml; keep exactly one\n\
         PASS  [L0] source-committed  a.d2, a.puml are tracked by git\n\
         2 checks: 1 passed, 1 failed\n"
    );
}

#[test]
fn untracked_source_fails() {
    let dir = repo("untracked_source");
    write(&dir, &["a.svg"]);
    commit(&dir);
    write(&dir, &["a.puml"]);
    let out = stdout(&dir, &["pair", "a.svg"], 1);
    assert!(
        out.contains("PASS  [L0] pair-naming  source a.puml\n"),
        "{out}"
    );
    assert!(
        out.contains("FAIL  [L0] source-committed  a.puml is not tracked by git; commit it\n"),
        "{out}"
    );
}

#[test]
fn ignored_source_fails() {
    let dir = repo("ignored_source");
    std::fs::write(dir.join(".gitignore"), "*.puml\n").unwrap();
    write(&dir, &["a.svg", "a.puml"]);
    commit(&dir);
    let out = stdout(&dir, &["pair", "a.svg"], 1);
    assert!(
        out.contains("FAIL  [L0] source-committed  a.puml is ignored by git; commit it with git add -f or change the ignore rule\n"),
        "{out}"
    );
}

#[test]
fn staged_source_counts_as_tracked() {
    let dir = repo("staged_source");
    write(&dir, &["a.svg", "a.puml"]);
    git(&dir, &["add", "a.puml"]);
    stdout(&dir, &["pair", "a.svg"], 0);
}

#[test]
fn source_in_a_subdirectory_is_checked_there() {
    let dir = repo("subdirectory");
    write(&dir, &["docs/a.svg", "docs/a.puml", "a.puml"]);
    git(&dir, &["add", "docs/a.puml"]);
    let svg = shown(&["docs", "a.svg"]);
    let out = stdout(&dir, &["pair", &svg], 0);
    assert!(out.contains("a.puml is tracked by git"), "{out}");
}

#[test]
fn directory_walk_visits_svg_files_in_sorted_order() {
    let dir = repo("walk_order");
    write(
        &dir,
        &[
            "docs/b.svg",
            "docs/b.puml",
            "docs/a.svg",
            "docs/a.d2",
            "docs/a/x.svg",
            "docs/a/x.drawio",
            "docs/sub/c.svg",
            "docs/sub/c.puml",
            "docs/sub/c.png",
            "docs/notes.md",
            "docs/upper.SVG",
            "docs/.hidden/h.svg",
            "docs/target/t.svg",
            "docs/node_modules/n.svg",
        ],
    );
    commit(&dir);
    let out = stdout(&dir, &["pair", "docs"], 0);
    let headers: Vec<&str> = out
        .lines()
        .filter(|l| !l.starts_with("PASS") && !l.starts_with("FAIL") && !l.contains(" checks: "))
        .collect();
    assert_eq!(
        headers,
        [
            shown(&["docs", "a", "x.svg"]),
            shown(&["docs", "a.svg"]),
            shown(&["docs", "b.svg"]),
            shown(&["docs", "sub", "c.svg"]),
        ],
        "{out}"
    );
    assert!(out.ends_with("8 checks: 8 passed, 0 failed\n"), "{out}");
}

#[test]
fn walk_of_a_directory_without_svg_files_is_clean() {
    let dir = repo("walk_empty");
    write(&dir, &["docs/readme.md"]);
    assert_eq!(
        stdout(&dir, &["pair", "docs"], 0),
        "0 checks: 0 passed, 0 failed\n"
    );
}

#[test]
fn walk_reports_every_file_and_exits_1_on_any_failure() {
    let dir = repo("walk_mixed");
    write(&dir, &["d/a.svg", "d/a.puml", "d/b.svg"]);
    commit(&dir);
    let out = stdout(&dir, &["pair", "d"], 1);
    assert!(out.ends_with("4 checks: 2 passed, 2 failed\n"), "{out}");
}

#[test]
fn outside_a_repository_exits_2() {
    let dir = scratch("pair-norepo", "outside");
    write(&dir, &["a.svg", "a.puml"]);
    // Stop git at this directory: the test runs inside the diagctl checkout.
    let assert = diagctl(&dir)
        .env("GIT_CEILING_DIRECTORIES", dir.parent().unwrap())
        .args(["pair", "a.svg"])
        .assert()
        .code(2)
        .stderr(contains("diagctl: a.svg: not inside a git work tree"));
    assert!(assert.get_output().stdout.is_empty());
}

#[test]
fn outside_a_repository_in_json_names_the_error() {
    let dir = scratch("pair-norepo", "outside_json");
    write(&dir, &["a.svg", "a.puml"]);
    let out = diagctl(&dir)
        .env("GIT_CEILING_DIRECTORIES", dir.parent().unwrap())
        .args(["pair", "--json", "a.svg"])
        .assert()
        .code(2)
        .get_output()
        .clone();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["results"], serde_json::json!([]));
    assert_eq!(v["errors"][0]["code"], "not_a_repository");
    assert_eq!(v["errors"][0]["file"], "a.svg");
}

#[cfg(unix)]
#[test]
fn missing_git_exits_2() {
    let dir = repo("missing_git");
    write(&dir, &["a.svg", "a.puml", "b.svg"]);
    diagctl(&dir)
        .env("PATH", "")
        .args(["pair", "a.svg", "b.svg"])
        .assert()
        .code(2)
        .stderr(contains("diagctl: cannot run git ("))
        .stderr(contains("needs the git command-line tool on PATH"));
}

#[test]
fn missing_path_and_non_svg_file_exit_2_and_others_are_checked() {
    let dir = repo("bad_args");
    write(&dir, &["a.svg", "a.puml"]);
    commit(&dir);
    let assert = diagctl(&dir)
        .args(["pair", "nope.svg", "a.puml", "a.svg"])
        .assert()
        .code(2)
        .stderr(contains("diagctl: nope.svg: "))
        .stderr(contains("diagctl: a.puml: not an .svg file"));
    let out = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    assert!(out.starts_with("a.svg\nPASS  [L0] pair-naming"), "{out}");
}

#[test]
fn json_envelope_lists_both_checks_per_file() {
    let dir = repo("json");
    write(&dir, &["a.svg", "a.puml", "b.svg"]);
    commit(&dir);
    let v = envelope(&dir, &["a.svg", "b.svg"], 1);
    assert_eq!(v["schema"], "diagctl/pair/v1");
    assert_eq!(
        v["results"][0],
        serde_json::json!({
            "file": "a.svg",
            "check": "pair-naming",
            "layer": 0,
            "status": "pass",
            "detail": "source a.puml",
        })
    );
    let checks: Vec<(&str, &str, &str)> = v["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["file"].as_str().unwrap(),
                r["check"].as_str().unwrap(),
                r["status"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        checks,
        [
            ("a.svg", "pair-naming", "pass"),
            ("a.svg", "source-committed", "pass"),
            ("b.svg", "pair-naming", "fail"),
            ("b.svg", "source-committed", "fail"),
        ]
    );
    assert_eq!(
        v["summary"],
        serde_json::json!({"checks": 4, "pass": 2, "fail": 2})
    );
    assert_eq!(v["errors"], serde_json::json!([]));
}

#[test]
fn pair_requires_a_path() {
    let dir = scratch("pair", "no_args");
    diagctl(&dir)
        .arg("pair")
        .assert()
        .code(2)
        .stderr(contains("<PATH>..."));
}
