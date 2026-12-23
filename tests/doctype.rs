//! A DOCTYPE without internal subset does not change the result of a check.

use assert_cmd::Command;
use serde_json::Value;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

const DOCTYPE: &str = "<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \
    \"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd\">";

/// Exit code and `results` of `check --json` for `svg`, without the file name.
fn check(svg: &str, target: &str) -> (Option<i32>, Value) {
    // Tests run in parallel, so each call has its own file.
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    let call = CALLS.fetch_add(1, Ordering::Relaxed);
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("doctype-{call}.svg"));
    std::fs::write(&file, svg).unwrap();
    let out = Command::cargo_bin("diagctl")
        .unwrap()
        .args(["check", "--json", "--target", target])
        .arg(&file)
        .output()
        .unwrap();
    std::fs::remove_file(&file).unwrap();
    let mut v: Value = serde_json::from_slice(&out.stdout).unwrap();
    for result in v["results"].as_array_mut().unwrap() {
        result.as_object_mut().unwrap().remove("file");
    }
    (out.status.code(), v["results"].take())
}

/// `svg` without its DOCTYPE, and with one.
fn pair(svg: &str) -> (String, String) {
    let without = match svg.find("<!DOCTYPE") {
        Some(start) => {
            let end = start + svg[start..].find('>').unwrap() + 1;
            format!("{}{}", &svg[..start], &svg[end..])
        }
        None => svg.to_string(),
    };
    let root = without.find("<svg").unwrap();
    let with = format!("{}{DOCTYPE}{}", &without[..root], &without[root..]);
    (without, with)
}

#[test]
fn every_fixture_has_the_same_results_with_a_doctype() {
    let mut compared = 0;
    for entry in std::fs::read_dir(Path::new("tests/fixtures")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        // These two cannot be loaded.
        if !name.ends_with(".svg") || ["malformed.svg", "not-utf8.svg"].contains(&name.as_str()) {
            continue;
        }
        let (without, with) = pair(&std::fs::read_to_string(&path).unwrap());
        for target in ["html", "markdown"] {
            let expected = check(&without, target);
            assert!(expected.1.as_array().unwrap().len() >= 11, "{name}");
            assert_eq!(check(&with, target), expected, "{name}, {target}");
        }
        compared += 1;
    }
    assert!(compared >= 30, "only {compared} fixtures compared");
}

/// The status of the check `id`.
fn status(checks: &Value, id: &str) -> String {
    let check = checks.as_array().unwrap().iter().find(|c| c["check"] == id);
    check.unwrap_or_else(|| panic!("no {id}: {checks}"))["status"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn a_wide_image_with_a_doctype_fails_dimensions() {
    let svg = format!(
        "{DOCTYPE}<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1600 800\" \
         width=\"1600\" height=\"800\"><text x=\"9\" y=\"40\" font-size=\"4\">a</text></svg>"
    );
    let (code, checks) = check(&svg, "markdown");
    assert_eq!(code, Some(1));
    assert_eq!(status(&checks, "viewbox-present"), "pass");
    assert_eq!(status(&checks, "dimensions"), "fail");
    assert_eq!(status(&checks, "min-font-size"), "fail");
}

#[test]
fn a_width_or_a_height_alone_fails_no_fixed_dimensions() {
    for size in ["width=\"9\"", "height=\"9\""] {
        let svg = format!(
            "{DOCTYPE}<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 9 9\" {size}/>"
        );
        let (_, checks) = check(&svg, "html");
        assert_eq!(status(&checks, "no-fixed-dimensions"), "fail", "{size}");
    }
}

/// Entities of an internal subset are replaced before a check reads a value.
#[test]
fn a_file_with_an_internal_subset_is_measured() {
    let svg = "<!DOCTYPE svg [<!ENTITY size \"4\">]>\
        <svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 90 60\">\
        <text x=\"9\" y=\"40\" font-size=\"&size;\">a</text></svg>";
    let (code, checks) = check(svg, "html");
    assert_eq!(code, Some(1));
    assert_eq!(status(&checks, "viewbox-present"), "pass");
    assert_eq!(status(&checks, "min-font-size"), "fail");
}

/// An export of the draw.io command line, with the DOCTYPE that it writes.
#[test]
fn a_drawio_export_is_measured() {
    let svg = std::fs::read_to_string("tests/fixtures/bg-drawio-transparent.svg").unwrap();
    assert!(svg.contains("<!DOCTYPE"));
    let (_, html) = check(&svg, "html");
    assert_eq!(status(&html, "viewbox-present"), "pass");
    assert_eq!(status(&html, "no-fixed-dimensions"), "fail");
}
