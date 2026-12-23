//! Keeps `skills/diagctl/SKILL.md` in step with the command line.

use assert_cmd::Command;

const SKILL: &str = include_str!("../skills/diagctl/SKILL.md");

fn help(command: &str) -> String {
    let out = Command::cargo_bin("diagctl")
        .unwrap()
        .args([command, "--help"])
        .output()
        .unwrap();
    assert!(out.status.success(), "no command `{command}`");
    String::from_utf8(out.stdout).unwrap()
}

/// Every `diagctl ...` command line in the skill, in code blocks and in inline
/// code.
fn command_lines() -> Vec<Vec<&'static str>> {
    SKILL
        .split(['`', '\n'])
        .filter_map(|part| part.trim().strip_prefix("diagctl "))
        .map(|rest| rest.split_whitespace().collect())
        .collect()
}

#[test]
fn commands_and_options_in_the_skill_exist() {
    let lines = command_lines();
    for command in ["optimize", "check", "pair"] {
        assert!(lines.iter().any(|l| l[0] == command), "{command} not found");
    }
    for line in lines {
        let help = help(line[0]);
        for option in line.iter().filter(|word| word.starts_with("--")) {
            assert!(help.contains(option), "{} has no {option}", line[0]);
        }
    }
}

#[test]
fn check_names_in_the_skill_exist() {
    let sources = [
        include_str!("../src/checks/dimensions.rs"),
        include_str!("../src/checks/min_font_size.rs"),
        include_str!("../src/checks/opaque_background.rs"),
        include_str!("../src/checks/aspect.rs"),
        include_str!("../src/pair.rs"),
        include_str!("../src/commands/pair.rs"),
    ]
    .concat();
    let table = SKILL.split("## Fix a failure").nth(1).unwrap();
    let names: Vec<&str> = table
        .lines()
        .filter_map(|line| line.strip_prefix("| `")?.split('`').next())
        .filter(|name| *name != "FAIL")
        .collect();
    assert_eq!(names.len(), 6);
    for name in names {
        assert!(sources.contains(&format!("\"{name}\"")), "no check {name}");
    }
}
