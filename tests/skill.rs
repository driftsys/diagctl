//! Keeps `skills/diagctl/SKILL.md` in step with the command line: runs its
//! commands, and compares its table with the checks that exist.

use assert_cmd::Command;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const SKILL: &str = include_str!("../skills/diagctl/SKILL.md");

/// Variables a git hook can set, which would point git at the wrong repository.
const GIT_VARS: [&str; 5] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_CEILING_DIRECTORIES",
];

/// A new git repository with the two files that the skill names.
fn repo(test: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("skill")
        .join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("docs")).unwrap();
    std::fs::copy("tests/fixtures/md-valid.svg", dir.join("docs/flow.svg")).unwrap();
    std::fs::write(dir.join("docs/flow.puml"), "x\n").unwrap();
    run(&dir, "git init -q");
    dir
}

/// Runs a command line without quotes in `dir`; returns its exit code and
/// stdout.
fn run(dir: &Path, line: &str) -> (i32, String) {
    let mut words = line.split_whitespace();
    let mut cmd = match words.next().unwrap() {
        "diagctl" => Command::cargo_bin("diagctl").unwrap(),
        "git" => Command::new("git"),
        other => panic!("the skill runs an unknown program: {other}"),
    };
    for var in GIT_VARS {
        cmd.env_remove(var);
    }
    let out = cmd.args(words).current_dir(dir).output().unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
    )
}

#[test]
fn commands_of_the_steps_pass_on_a_good_diagram() {
    let block = SKILL.split("```sh").nth(1).unwrap();
    let lines: Vec<&str> = block
        .split("```")
        .next()
        .unwrap()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let starts = [
        "diagctl optimize --write ",
        "diagctl check --target markdown ",
        "git add ",
        "diagctl pair ",
    ];
    assert_eq!(lines.len(), starts.len());
    let dir = repo("steps");
    for (line, start) in lines.iter().zip(starts) {
        assert!(line.starts_with(start), "expected `{start}`, got `{line}`");
        let (code, out) = run(&dir, line);
        assert_eq!(code, 0, "{line}\n{out}");
    }
}

#[test]
fn inline_commands_are_accepted() {
    let dir = repo("inline");
    let commands: Vec<&str> = SKILL
        .lines()
        .flat_map(|line| line.split('`').skip(1).step_by(2))
        .filter(|code| code.starts_with("diagctl "))
        .collect();
    assert_eq!(commands.len(), 4, "{commands:?}");
    for command in commands {
        // `freshness` needs a renderer; the real ones are tested in
        // tests/freshness.rs. Its options must exist all the same.
        if command.starts_with("diagctl freshness ") {
            let help = run(&dir, "diagctl freshness --help").1;
            assert!(help.contains("diagctl freshness diagram.svg"), "{help}");
            assert!(SKILL.contains("`--drawio-args ") && help.contains("--drawio-args <ARGS>"));
            continue;
        }
        let line = if command.ends_with("--help") {
            command.to_string()
        } else {
            format!("{command} docs/flow.svg")
        };
        // 1 is a failed check: the fixture is made for Markdown, not for HTML.
        let (code, out) = run(&dir, &line);
        assert!(code == 0 || code == 1, "{line}: exit {code}\n{out}");
    }
}

#[test]
fn each_display_has_its_target() {
    for (display, target) in [
        ("| a Markdown image", "--target markdown`"),
        ("| `<svg>` markup", "--target html`"),
    ] {
        let row = SKILL.lines().find(|line| line.starts_with(display));
        assert!(row.unwrap().contains(target), "{row:?}");
    }
}

#[test]
fn the_table_lists_exactly_the_checks_that_exist() {
    let dir = repo("checks");
    let mut real = BTreeSet::new();
    for line in [
        "diagctl check --target html --json docs/flow.svg",
        "diagctl check --target markdown --json docs/flow.svg",
        "diagctl pair --json docs/flow.svg",
    ] {
        let json: serde_json::Value = serde_json::from_str(&run(&dir, line).1).unwrap();
        for result in json["results"].as_array().unwrap() {
            real.insert(result["check"].as_str().unwrap().to_string());
        }
    }
    let table = SKILL.split("## Fix a failure").nth(1).unwrap();
    let listed: Vec<String> = table
        .lines()
        .filter_map(|line| line.strip_prefix("| `")?.split('`').next())
        .map(str::to_string)
        .collect();
    assert_eq!(
        listed.len(),
        real.len(),
        "a check is listed twice or missing"
    );
    assert_eq!(listed.into_iter().collect::<BTreeSet<_>>(), real);
}
