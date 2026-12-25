//! `diagctl freshness` with the fake renderer of `examples/fake_renderer.rs`,
//! and, in the ignored tests, with the real renderers (`just test-renderers`).

use assert_cmd::Command;
use predicates::str::contains;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const VARIABLES: [&str; 3] = ["DIAGCTL_D2", "DIAGCTL_DRAWIO", "DIAGCTL_PLANTUML"];

/// An empty directory for one test.
fn dir(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("freshness")
        .join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Cargo builds the examples with the tests, next to the program.
fn fake_renderer() -> PathBuf {
    let path = Path::new(env!("CARGO_BIN_EXE_diagctl"))
        .with_file_name("examples")
        .join(format!("fake_renderer{}", std::env::consts::EXE_SUFFIX));
    assert!(path.is_file(), "run `cargo build --examples` first");
    path
}

/// `diagctl` run in `dir` with the fake renderer in place of all three.
fn diagctl(dir: &Path) -> Command {
    let mut cmd = Command::cargo_bin("diagctl").unwrap();
    cmd.current_dir(dir).env_remove("CLICOLOR_FORCE");
    for name in VARIABLES {
        cmd.env(name, fake_renderer());
    }
    cmd
}

/// The SVG that the fake renderer makes of `text`, optimized.
fn svg(ext: &str, text: &str, options: &str) -> String {
    let root = match ext {
        "d2" => " data-d2-version=\"1.2.3\"",
        "drawio" => " id=\"ge-svg-committed\"",
        _ => "",
    };
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 9 9\"{root}><title>{text}</title><desc>{options}</desc></svg>\n"
    )
}

/// Writes a source and the optimized SVG that the fake renderer makes of it.
fn write_pair(dir: &Path, name: &str, ext: &str, text: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join(format!("{name}.{ext}")), text).unwrap();
    let file = dir.join(format!("{name}.svg"));
    std::fs::write(&file, svg(ext, text, "")).unwrap();
    diagctl(dir)
        .args(["optimize", "--write", "--"])
        .arg(&file)
        .assert()
        .success();
}

fn json(cmd: &mut Command, code: i32) -> serde_json::Value {
    let assert = cmd.assert().code(code);
    serde_json::from_slice(&assert.get_output().stdout).unwrap()
}

#[test]
fn an_svg_that_matches_its_source_is_fresh() {
    let dir = dir("fresh");
    for ext in ["d2", "drawio", "puml"] {
        write_pair(&dir, ext, ext, "a -> b");
    }
    diagctl(&dir)
        .args(["freshness", "."])
        .assert()
        .code(0)
        .stdout(contains("d2.svg  matches d2.d2 (d2 1.2.3)"))
        .stdout(contains("matches drawio.drawio (drawio 1.2.3)"))
        .stdout(contains("matches puml.puml (plantuml 1.2.3)"))
        .stdout(contains("3 files: 3 fresh, 0 stale, 0 skipped\n"));
}

#[test]
fn a_changed_source_is_stale_and_no_file_is_changed() {
    let dir = dir("stale");
    for ext in ["d2", "drawio", "puml"] {
        write_pair(&dir, ext, ext, "a -> b");
        std::fs::write(dir.join(format!("{ext}.{ext}")), "a -> c").unwrap();
    }
    let files = || {
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .map(|p| (p.clone(), std::fs::read(p).unwrap()))
            .collect();
        files.sort();
        files
    };
    let before = files();
    diagctl(&dir)
        .args(["freshness", "d2.svg", "drawio.svg", "puml.svg"])
        .assert()
        .code(1)
        .stdout(contains(
            "FAIL  d2.svg  differs from d2.d2 rendered by d2 1.2.3",
        ))
        .stdout(contains(
            " d2.d2 d2.svg && diagctl optimize --write d2.svg\n",
        ))
        .stdout(contains("in --drawio-args\n"))
        .stdout(contains("in --plantuml-args\n"))
        .stdout(contains("3 files: 0 fresh, 3 stale, 0 skipped\n"));
    assert_eq!(files(), before);
}

#[test]
fn options_reach_the_renderer() {
    let dir = dir("options");
    for (ext, option) in [
        ("d2", "--d2-args"),
        ("drawio", "--drawio-args"),
        ("puml", "--plantuml-args"),
    ] {
        write_pair(&dir, ext, ext, "a");
        let file = dir.join(format!("{ext}.svg"));
        std::fs::write(&file, svg(ext, "a", "--one --two")).unwrap();
        diagctl(&dir)
            .args(["freshness", option, "--one  --two"])
            .arg(&file)
            .assert()
            .code(0);
        diagctl(&dir).arg("freshness").arg(&file).assert().code(1);
    }
}

#[test]
fn an_svg_that_is_not_optimized_is_stale() {
    let dir = dir("not-optimized");
    write_pair(&dir, "a", "puml", "a");
    let raw = svg("puml", "a", "").replace("<title>", "<!-- c --><title>");
    std::fs::write(dir.join("a.svg"), &raw).unwrap();
    diagctl(&dir)
        .args(["freshness", "a.svg"])
        .assert()
        .code(1)
        .stdout(contains("but is not optimized\n"))
        .stdout(contains("regenerate: diagctl optimize --write a.svg\n"));
    assert_eq!(std::fs::read_to_string(dir.join("a.svg")).unwrap(), raw);
}

#[test]
fn a_source_argument_names_its_svg_and_each_svg_is_compared_once() {
    let dir = dir("source-argument");
    write_pair(&dir, "a", "d2", "a");
    diagctl(&dir)
        .args(["freshness", "a.d2", "a.svg"])
        .assert()
        .code(0)
        .stdout(contains("1 file: 1 fresh, 0 stale, 0 skipped\n"));
}

#[test]
fn a_file_in_another_directory_whose_name_starts_with_a_dash_is_rendered() {
    let dir = dir("dash");
    for ext in ["d2", "drawio", "puml"] {
        write_pair(&dir.join("sub dir"), &format!("-{ext}"), ext, "a");
    }
    diagctl(&dir)
        .args(["freshness", "sub dir"])
        .assert()
        .code(0)
        .stdout(contains("3 files: 3 fresh"));
}

#[test]
fn json_reports_every_field() {
    let dir = dir("json");
    write_pair(&dir, "a", "d2", "a");
    write_pair(&dir, "b", "puml", "b");
    std::fs::write(dir.join("b.puml"), "changed").unwrap();
    std::fs::write(dir.join("c.svg"), svg("", "c", "")).unwrap();
    let v = json(diagctl(&dir).args(["freshness", "--json", "a.svg", "."]), 1);
    assert_eq!(v["schema"], "diagctl/freshness/v1");
    assert_eq!(
        v["summary"],
        serde_json::json!({"files": 3, "pass": 1, "fail": 1, "skip": 1})
    );
    let results = v["results"].as_array().unwrap();
    assert_eq!(results[0]["file"], "a.svg");
    assert_eq!(results[0]["source"], "a.d2");
    assert_eq!(results[0]["renderer"], "d2");
    assert_eq!(results[0]["renderer_version"], "1.2.3");
    assert_eq!(results[0]["status"], "pass");
    assert!(results[0].get("regenerate").is_none());
    let find = |status: &str| results.iter().find(|r| r["status"] == status).unwrap();
    assert!(find("fail")["regenerate"]
        .as_str()
        .unwrap()
        .contains(" -tsvg "));
    assert!(find("skip").get("source").is_none());
}

#[test]
fn a_file_that_cannot_be_compared_is_an_error_and_the_others_are_compared() {
    let dir = dir("errors");
    write_pair(&dir, "good", "d2", "a");
    std::fs::write(dir.join("alone.svg"), svg("", "a", "")).unwrap();
    write_pair(&dir, "two", "d2", "a");
    std::fs::write(dir.join("two.puml"), "a").unwrap();
    std::fs::write(dir.join("new.d2"), "a").unwrap();
    std::fs::write(dir.join("notes.txt"), "a").unwrap();
    write_pair(&dir, "broken", "d2", "a");
    std::fs::write(dir.join("broken.svg"), "<svg").unwrap();
    write_pair(&dir, "old", "d2", "a");
    let old = svg("d2", "a", "").replace("1.2.3", "1.2.2");
    std::fs::write(dir.join("old.svg"), old).unwrap();
    let v = json(
        diagctl(&dir).args([
            "freshness",
            "--json",
            "missing.svg",
            "alone.svg",
            "two.svg",
            "new.d2",
            "notes.txt",
            "broken.svg",
            "old.svg",
            "good.svg",
        ]),
        2,
    );
    let mut codes: Vec<_> = v["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["file"].as_str().unwrap(), e["code"].as_str().unwrap()))
        .collect();
    codes.sort();
    assert_eq!(
        codes,
        [
            ("alone.svg", "no_source"),
            ("broken.svg", "parse_failed"),
            ("missing.svg", "read_failed"),
            ("new.d2", "no_svg"),
            ("notes.txt", "unsupported_file"),
            ("old.svg", "renderer_version_mismatch"),
            ("two.svg", "ambiguous_source"),
        ]
    );
    assert_eq!(v["results"].as_array().unwrap().len(), 1);
    assert_eq!(v["results"][0]["file"], "good.svg");
}

#[test]
fn a_renderer_that_fails_or_writes_nothing_is_an_error() {
    let dir = dir("renderer-fails");
    for ext in ["d2", "drawio", "puml"] {
        write_pair(&dir, ext, ext, "a");
        let file = format!("{ext}.svg");
        let run = |mode: &str| {
            diagctl(&dir)
                .env("FAKE_MODE", mode)
                .args(["freshness", &file])
                .assert()
                .code(2)
                .stdout("")
        };
        run("fail")
            .stderr(contains(" failed: exit "))
            .stderr(contains("3: line 2: [31msyntax error\n"));
        run("silent").stderr(contains("it wrote no SVG"));
        if ext != "drawio" {
            run("two").stderr(contains("its output is not one SVG"));
        }
    }
}

#[test]
fn a_missing_renderer_is_an_error_with_an_install_hint() {
    let dir = dir("no-renderer");
    write_pair(&dir, "a", "d2", "a");
    write_pair(&dir, "b", "puml", "a");
    diagctl(&dir)
        .env("DIAGCTL_D2", dir.join("absent"))
        .args(["freshness", "a.svg", "b.svg"])
        .assert()
        .code(2)
        .stderr(contains(
            "a.svg: cannot find d2: install it from https://d2lang.com/tour/install or set DIAGCTL_D2 to its path",
        ))
        .stdout(contains("PASS  b.svg"));
}

#[test]
fn a_renderer_that_hangs_is_stopped_with_its_helper_processes() {
    let dir = dir("hang");
    write_pair(&dir, "a", "d2", "a");
    let beat = dir.join("beat");
    let start = Instant::now();
    diagctl(&dir)
        .env("FAKE_MODE", "hang")
        .env("FAKE_BEAT", &beat)
        .env("FAKE_BEATS", "1200")
        .args(["freshness", "--timeout", "5", "a.svg"])
        .assert()
        .code(2)
        .stderr(contains(
            "d2 did not exit within 5 s and was stopped (see --timeout)",
        ));
    // The helper runs for 60 s when it is not stopped.
    assert!(start.elapsed() < Duration::from_secs(50));
    assert_stopped(&beat);
}

/// The helper process that writes `beat` ran and does not run any more.
fn assert_stopped(beat: &Path) {
    let last = std::fs::read(beat).expect("the helper process ran");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(std::fs::read(beat).unwrap(), last, "the helper still runs");
}

#[test]
fn a_version_query_that_hangs_is_stopped() {
    let dir = dir("hang-version");
    write_pair(&dir, "a", "d2", "a");
    diagctl(&dir)
        .env("FAKE_MODE", "hang-version")
        .env("FAKE_BEAT", dir.join("beat"))
        .env("FAKE_BEATS", "600")
        .args(["freshness", "--timeout", "1", "a.svg"])
        .assert()
        .code(2)
        .stderr(contains("did not exit within 1 s"));
}

/// The helper keeps the output of the renderer open.
#[test]
fn a_helper_that_outlives_the_renderer_does_not_block() {
    let dir = dir("leave");
    write_pair(&dir, "a", "puml", "a");
    let start = Instant::now();
    // On Windows the helper also inherits the output of diagctl, so reading
    // that output here would wait for the helper.
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_diagctl"))
        .current_dir(&dir)
        .env("DIAGCTL_PLANTUML", fake_renderer())
        .env("FAKE_MODE", "leave")
        .env("FAKE_BEAT", dir.join("beat"))
        .env("FAKE_BEATS", "400")
        .args(["freshness", "a.svg"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(0));
    assert!(start.elapsed() < Duration::from_secs(15));
}

#[cfg(unix)]
#[test]
fn a_signal_stops_the_renderer_and_removes_its_files() {
    let dir = dir("signal");
    write_pair(&dir, "a", "d2", "a");
    let (beat, tmp) = (dir.join("beat"), dir.join("tmp"));
    std::fs::create_dir(&tmp).unwrap();
    for (name, code) in [("INT", 130), ("TERM", 143)] {
        let _ = std::fs::remove_file(&beat);
        let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_diagctl"))
            .current_dir(&dir)
            .env("DIAGCTL_D2", fake_renderer())
            .env("FAKE_MODE", "hang")
            .env("FAKE_BEAT", &beat)
            .env("FAKE_BEATS", "1200")
            .env("TMPDIR", &tmp)
            .args(["freshness", "a.svg"])
            .spawn()
            .unwrap();
        let start = Instant::now();
        while !beat.exists() && start.elapsed() < Duration::from_secs(40) {
            std::thread::sleep(Duration::from_millis(20));
        }
        Command::new("kill")
            .args(["-s", name, &child.id().to_string()])
            .assert()
            .success();
        let start = Instant::now();
        assert_eq!(child.wait().unwrap().code(), Some(code));
        // Without the signal, the time limit is 60 s.
        assert!(start.elapsed() < Duration::from_secs(30));
        assert_stopped(&beat);
        assert_eq!(std::fs::read_dir(&tmp).unwrap().count(), 0);
    }
}

#[test]
fn a_named_svg_without_a_source_is_an_error_in_any_order() {
    let dir = dir("order");
    std::fs::write(dir.join("alone.svg"), svg("", "a", "")).unwrap();
    for args in [[".", "alone.svg"], ["alone.svg", "."]] {
        diagctl(&dir)
            .arg("freshness")
            .args(args)
            .assert()
            .code(2)
            .stderr(contains("alone.svg: no source next to it"));
    }
    diagctl(&dir)
        .args(["freshness", "."])
        .assert()
        .code(0)
        .stdout(contains("0 fresh, 0 stale, 1 skipped"));
}

#[test]
fn a_renderer_runs_in_the_directory_of_the_source() {
    let dir = dir("include");
    for ext in ["d2", "drawio", "puml"] {
        write_pair(&dir.join("sub"), ext, ext, "a");
    }
    // An include in the current directory is not used.
    std::fs::write(dir.join("include.txt"), "x").unwrap();
    diagctl(&dir).args(["freshness", "sub"]).assert().code(0);
    std::fs::write(dir.join("sub/include.txt"), "x").unwrap();
    diagctl(&dir)
        .args(["freshness", "sub"])
        .assert()
        .code(1)
        .stdout(contains("0 fresh, 3 stale"));
}

#[test]
fn relative_paths_to_the_renderer_and_the_temporary_directory_work() {
    let dir = dir("relative");
    let name = format!("bin/fake{}", std::env::consts::EXE_SUFFIX);
    std::fs::create_dir(dir.join("bin")).unwrap();
    std::fs::create_dir(dir.join("tmp")).unwrap();
    std::fs::copy(fake_renderer(), dir.join(&name)).unwrap();
    write_pair(&dir.join("sub"), "a", "drawio", "a");
    diagctl(&dir)
        .env("DIAGCTL_DRAWIO", &name)
        .envs(["TMPDIR", "TMP", "TEMP"].map(|v| (v, "tmp")))
        .args(["freshness", "sub/a.svg"])
        .assert()
        .code(0);
}

#[test]
fn an_output_option_of_the_user_cannot_redirect_the_render() {
    let dir = dir("output-option");
    write_pair(&dir, "a", "drawio", "a");
    std::fs::write(dir.join("other.svg"), "keep").unwrap();
    diagctl(&dir)
        .args(["freshness", "--drawio-args", "-o other.svg", "a.svg"])
        .assert()
        .code(0);
    assert_eq!(std::fs::read(dir.join("other.svg")).unwrap(), b"keep");
}

#[test]
fn text_from_an_svg_cannot_add_a_line_to_the_report() {
    let dir = dir("control");
    write_pair(&dir, "a", "d2", "a");
    let forged = svg("d2", "a", "").replace("1.2.3", "1&#10;PASS  a.svg&#x9b;31m");
    std::fs::write(dir.join("a.svg"), forged).unwrap();
    diagctl(&dir)
        .args(["freshness", "a.svg"])
        .assert()
        .code(2)
        .stderr(contains("rendered by d2 1PASS  a.svg31m, but d2 1.2.3"));
}

#[test]
fn temporary_files_are_removed() {
    let dir = dir("temporary");
    write_pair(&dir, "a", "drawio", "a");
    let tmp = dir.join("tmp");
    std::fs::create_dir(&tmp).unwrap();
    for (mode, code) in [("", 0), ("fail", 2)] {
        diagctl(&dir)
            .env("FAKE_MODE", mode)
            .envs(["TMPDIR", "TMP", "TEMP"].map(|name| (name, &tmp)))
            .args(["freshness", "a.svg"])
            .assert()
            .code(code);
        assert_eq!(std::fs::read_dir(&tmp).unwrap().count(), 0);
    }
}

#[test]
fn a_timeout_of_zero_is_refused() {
    diagctl(&dir("zero"))
        .args(["freshness", "--timeout", "0", "a.svg"])
        .assert()
        .code(2)
        .stderr(contains("--timeout"));
}

/// Renders a source with the real renderer through the `regenerate` command
/// of the report, then changes the source.
#[cfg(unix)]
fn real_renderer(ext: &str, args: &[&str], source: &str, changed: &str) {
    let dir = dir(&format!("real-{ext}"));
    let bin = Path::new(env!("CARGO_BIN_EXE_diagctl")).parent().unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let freshness = |json: bool| {
        let mut cmd = Command::cargo_bin("diagctl").unwrap();
        cmd.current_dir(&dir).arg("freshness").args(args);
        if json {
            cmd.arg("--json");
        }
        cmd.arg("a.svg");
        cmd
    };
    std::fs::write(dir.join(format!("a.{ext}")), source).unwrap();
    std::fs::write(
        dir.join("a.svg"),
        "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
    )
    .unwrap();
    let v = json(&mut freshness(true), 1);
    if let Ok(pinned) = std::env::var(format!("PINNED_{}", ext.to_uppercase())) {
        assert_eq!(v["results"][0]["renderer_version"], pinned);
    }
    let regenerate = v["results"][0]["regenerate"].as_str().unwrap();
    Command::new("sh")
        .args(["-ec", regenerate])
        .current_dir(&dir)
        .env("PATH", path)
        .assert()
        .success();
    freshness(false)
        .assert()
        .code(0)
        .stdout(predicates::str::starts_with("PASS  a.svg"));
    std::fs::write(dir.join(format!("a.{ext}")), changed).unwrap();
    freshness(false).assert().code(1);
}

#[cfg(unix)]
#[test]
#[ignore = "needs d2"]
fn real_d2() {
    real_renderer("d2", &["--d2-args", "--pad 20"], "a -> b", "a -> c");
}

#[cfg(unix)]
#[test]
#[ignore = "needs plantuml"]
fn real_plantuml() {
    let source = |to: &str| format!("@startuml other-name\nAlice -> {to}: hé\n@enduml\n");
    real_renderer("puml", &[], &source("Bob"), &source("Carol"));
}

#[cfg(unix)]
#[test]
#[ignore = "needs drawio"]
fn real_drawio() {
    let source = |label: &str| {
        format!(
            r#"<mxfile><diagram name="P"><mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/><mxCell id="2" value="{label}" style="html=0;" vertex="1" parent="1"><mxGeometry x="20" y="20" width="120" height="60" as="geometry"/></mxCell></root></mxGraphModel></diagram></mxfile>"#
        )
    };
    let args = std::env::var("DRAWIO_TEST_ARGS").unwrap_or_default();
    let args = format!("{args} --svg-theme light");
    real_renderer(
        "drawio",
        &["--drawio-args", &args],
        &source("One"),
        &source("Two"),
    );
}
