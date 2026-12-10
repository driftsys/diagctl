//! CLI tests of `diagctl optimize`.

use assert_cmd::Command;
use predicates::prelude::*;
use predicates::str::contains;
use std::path::PathBuf;

const MESSY: &str = "tests/fixtures/opt-inkscape.svg";
const CLEAN: &str = "tests/fixtures/opt-optimized.svg";
const PARITY_FAIL: &str = "tests/fixtures/opt-parity-fail.svg";

fn diagctl() -> Command {
    let mut cmd = Command::cargo_bin("diagctl").unwrap();
    cmd.env_remove("CLICOLOR_FORCE").env_remove("NO_COLOR");
    cmd
}

fn stdout_text(args: &[&str], code: i32) -> String {
    let out = diagctl()
        .args(args)
        .assert()
        .code(code)
        .get_output()
        .clone();
    String::from_utf8(out.stdout).unwrap()
}

fn envelope(args: &[&str], code: i32) -> serde_json::Value {
    let mut all = vec!["optimize", "--json"];
    all.extend_from_slice(args);
    serde_json::from_str(&stdout_text(&all, code)).unwrap()
}

/// Copies `fixture` to a fresh file in a directory of its own for `test`.
fn scratch(test: &str, fixture: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(PathBuf::from(fixture).file_name().unwrap());
    std::fs::copy(fixture, &path).unwrap();
    path
}

#[test]
fn reports_savings_without_writing_and_exits_0() {
    let path = scratch("reports_savings", MESSY);
    let before = std::fs::read(&path).unwrap();
    let p = path.to_str().unwrap();
    let out = stdout_text(&["optimize", p], 0);
    assert_eq!(
        out,
        format!(
            "PASS  {p}  1266 -> 577 bytes (-689), pixels identical, not written (use --write)\n\
             1 file: 1 passed, 0 failed, 1 would change\n"
        )
    );
    assert_eq!(
        std::fs::read(&path).unwrap(),
        before,
        "file must not change"
    );
}

#[test]
fn write_rewrites_the_file_and_a_second_run_finds_nothing() {
    let path = scratch("write_rewrites", MESSY);
    let p = path.to_str().unwrap();
    let out = stdout_text(&["optimize", "--write", p], 0);
    assert!(out.contains("pixels identical, written\n"), "{out}");
    assert!(
        out.ends_with("1 file: 1 passed, 0 failed, 1 written\n"),
        "{out}"
    );
    let written = std::fs::read_to_string(&path).unwrap();
    assert_eq!(written.len(), 577);
    for kept in [
        "viewBox=\"0 0 120 60\"",
        "<title>Two boxes</title>",
        "<desc>A box labelled A next to a box labelled B.</desc>",
        "<g id=\"layer1\">",
        "> <tspan>B</tspan> <",
    ] {
        assert!(written.contains(kept), "{kept} missing in {written}");
    }
    for dropped in [
        "<?xml",
        "<!DOCTYPE",
        "<!--",
        "<metadata",
        "inkscape",
        "sodipodi",
        "<defs",
        "\n  <",
    ] {
        assert!(!written.contains(dropped), "{dropped} left in {written}");
    }
    assert!(written.ends_with("</svg>\n"));

    let again = stdout_text(&["optimize", "--write", p], 0);
    assert_eq!(
        again,
        format!(
            "PASS  {p}  already optimized (577 bytes)\n1 file: 1 passed, 0 failed, 0 written\n"
        )
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), written);
}

#[test]
fn already_optimized_file_exits_0() {
    let out = stdout_text(&["optimize", CLEAN], 0);
    assert_eq!(
        out,
        format!("PASS  {CLEAN}  already optimized (130 bytes)\n1 file: 1 passed, 0 failed, 0 would change\n")
    );
}

#[test]
fn parity_failure_exits_1_and_does_not_write() {
    let path = scratch("parity_failure", PARITY_FAIL);
    let before = std::fs::read(&path).unwrap();
    let p = path.to_str().unwrap();
    for args in [vec!["optimize", p], vec!["optimize", "--write", p]] {
        let out = stdout_text(&args, 1);
        assert!(
            out.starts_with(&format!(
                "FAIL  {p}  365 -> 137 bytes (-228), 100 of 400 pixels differ at 1x, not written\n"
            )),
            "{out}"
        );
        assert!(out.contains("\n1 file: 0 passed, 1 failed, 0 "), "{out}");
    }
    assert_eq!(
        std::fs::read(&path).unwrap(),
        before,
        "file must not change"
    );
}

#[test]
fn many_files_are_reported_in_order_with_one_summary() {
    let out = stdout_text(&["optimize", MESSY, CLEAN, PARITY_FAIL], 1);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 4, "{out}");
    assert!(lines[0].starts_with(&format!("PASS  {MESSY}  ")));
    assert!(lines[1].starts_with(&format!("PASS  {CLEAN}  ")));
    assert!(lines[2].starts_with(&format!("FAIL  {PARITY_FAIL}  ")));
    assert_eq!(lines[3], "3 files: 2 passed, 1 failed, 1 would change");
}

#[test]
fn write_skips_failing_files_and_writes_the_others() {
    let messy = scratch("write_skips_failing_a", MESSY);
    let fail = scratch("write_skips_failing_b", PARITY_FAIL);
    let fail_before = std::fs::read(&fail).unwrap();
    let out = stdout_text(
        &[
            "optimize",
            "--write",
            messy.to_str().unwrap(),
            fail.to_str().unwrap(),
        ],
        1,
    );
    assert!(
        out.ends_with("2 files: 1 passed, 1 failed, 1 written\n"),
        "{out}"
    );
    assert_eq!(std::fs::read_to_string(&messy).unwrap().len(), 577);
    assert_eq!(std::fs::read(&fail).unwrap(), fail_before);
}

#[test]
fn unreadable_and_malformed_files_exit_2_and_others_are_still_processed() {
    let assert = diagctl()
        .args([
            "optimize",
            "tests/fixtures/missing.svg",
            "tests/fixtures/malformed.svg",
            CLEAN,
        ])
        .assert()
        .code(2)
        .stderr(contains("diagctl: tests/fixtures/missing.svg: "))
        .stderr(contains("diagctl: tests/fixtures/malformed.svg: "));
    let out = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    assert!(
        out.starts_with(&format!("PASS  {CLEAN}  already optimized")),
        "{out}"
    );
    assert!(
        out.ends_with("1 file: 1 passed, 0 failed, 0 would change\n"),
        "{out}"
    );
}

#[test]
fn no_summary_when_no_file_loads() {
    diagctl()
        .args(["optimize", "tests/fixtures/missing.svg"])
        .assert()
        .code(2)
        .stdout("");
}

#[test]
fn requires_a_file() {
    diagctl()
        .arg("optimize")
        .assert()
        .code(2)
        .stderr(contains("required"));
}

#[test]
fn json_reports_each_file() {
    let v = envelope(&[MESSY, CLEAN, PARITY_FAIL], 1);
    assert_eq!(v["schema"], "diagctl/optimize/v1");
    assert_eq!(v["errors"], serde_json::json!([]));
    assert_eq!(
        v["summary"],
        serde_json::json!({"files": 3, "pass": 2, "fail": 1, "changed": 1, "written": 0})
    );
    let results = v["results"].as_array().unwrap();
    assert_eq!(results.len(), 3);
    assert_eq!(
        results[0],
        serde_json::json!({
            "file": MESSY,
            "status": "pass",
            "changed": true,
            "written": false,
            "bytes_before": 1266,
            "bytes_after": 577,
            "detail": "1266 -> 577 bytes (-689), pixels identical, not written (use --write)",
        })
    );
    assert_eq!(results[1]["status"], "pass");
    assert_eq!(results[1]["changed"], false);
    assert_eq!(results[1]["bytes_before"], results[1]["bytes_after"]);
    assert_eq!(results[2]["status"], "fail");
    assert_eq!(results[2]["changed"], true);
    assert_eq!(results[2]["written"], false);
}

#[test]
fn json_write_counts_written_files() {
    let path = scratch("json_write", MESSY);
    let v = envelope(&["--write", path.to_str().unwrap()], 0);
    assert_eq!(v["results"][0]["written"], true);
    assert_eq!(v["summary"]["written"], 1);
    assert_eq!(v["summary"]["changed"], 1);
}

#[test]
fn json_reports_errors_with_stable_codes() {
    let v = envelope(
        &["tests/fixtures/missing.svg", "tests/fixtures/malformed.svg"],
        2,
    );
    let codes: Vec<&str> = v["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["code"].as_str().unwrap())
        .collect();
    assert_eq!(codes, ["read_failed", "parse_failed"]);
    assert_eq!(v["errors"][0]["file"], "tests/fixtures/missing.svg");
    assert_eq!(v["results"], serde_json::json!([]));
}

#[test]
fn json_has_no_colour_or_summary_line() {
    let out = diagctl()
        .args(["optimize", "--json", CLEAN])
        .env("CLICOLOR_FORCE", "1")
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(!text.contains('\x1b'));
    assert!(!text.contains("1 file:"));
}

#[test]
fn clicolor_force_colours_only_the_state_word() {
    let out = diagctl()
        .args(["optimize", CLEAN, PARITY_FAIL])
        .env("CLICOLOR_FORCE", "1")
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("\x1b[32mPASS\x1b[0m  "), "{text:?}");
    assert!(text.contains("\x1b[31mFAIL\x1b[0m  "), "{text:?}");
    assert!(!text.lines().last().unwrap().contains('\x1b'));
}

#[test]
fn text_has_no_colour_when_piped() {
    let out = stdout_text(&["optimize", CLEAN], 0);
    assert!(!out.contains('\x1b'));
}

#[test]
fn help_shows_write_flag() {
    diagctl()
        .args(["optimize", "--help"])
        .assert()
        .success()
        .stdout(contains("--write"))
        .stdout(contains("not yet implemented").not());
}
