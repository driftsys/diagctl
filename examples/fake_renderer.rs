//! Stands in for d2, drawio and plantuml in `tests/freshness.rs`, so that the
//! tests need no renderer. `FAKE_MODE` selects a fault. The SVG it writes
//! holds the source text and the options, so a change of either changes it.

use std::io::Read;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = std::env::var("FAKE_MODE").unwrap_or_default();
    if mode == "beat" {
        // The helper process of `hang`: shows that it is alive for 20 s.
        for n in 0..400 {
            std::fs::write(std::env::var("FAKE_BEAT").unwrap(), n.to_string()).unwrap();
            std::thread::sleep(Duration::from_millis(50));
        }
        return;
    }
    if args == ["--version"] || args == ["-version"] {
        println!("Fake version v1.2.3 (test)");
        return;
    }
    match mode.as_str() {
        "fail" => {
            println!("<svg xmlns=\"http://www.w3.org/2000/svg\"/>");
            eprintln!("line 2: \x1b[31msyntax error");
            std::process::exit(3);
        }
        "silent" => return,
        "hang" => {
            std::process::Command::new(std::env::current_exe().unwrap())
                .env("FAKE_MODE", "beat")
                .spawn()
                .unwrap()
                .wait()
                .unwrap();
            return;
        }
        _ => {}
    }
    let source = if args.iter().any(|a| a == "-pipe") {
        let mut text = String::new();
        std::io::stdin().read_to_string(&mut text).unwrap();
        text
    } else {
        // d2: `[options] INPUT -`; drawio: `[options] -o OUTPUT INPUT`.
        let input = args.iter().rfind(|a| *a != "-").expect("an input is given");
        assert!(input.starts_with("./"), "{input}");
        std::fs::read_to_string(input).unwrap()
    };
    let options: Vec<&str> = args
        .iter()
        .filter(|a| a.starts_with("--"))
        .map(String::as_str)
        .collect();
    let output = args.iter().position(|a| a == "-o").map(|i| &args[i + 1]);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = match output {
        Some(_) => format!(" id=\"ge-svg-{nanos}\""),
        None if args.last().is_some_and(|a| a == "-") => " data-d2-version=\"1.2.3\"".to_string(),
        None => String::new(),
    };
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 9 9\"{root}><!-- fake --><title>{}</title><desc>{}</desc></svg>",
        escaped(&source),
        options.join(" ")
    );
    match output {
        Some(path) => std::fs::write(Path::new(path), svg).unwrap(),
        None if mode == "two" => println!("{svg}{svg}"),
        None => print!("{svg}"),
    }
}
