mod checks;
mod cli;
mod color;
mod commands;
mod contract;
mod geom;
mod optimize;
mod output;
mod pair;
mod parity;
mod render;
mod scheme;
mod svg;

use clap::Parser;
use cli::{Cli, Command};

fn main() {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Check {
            target,
            json,
            strict,
            files,
        } => commands::check::run(&files, target, json, strict),
        Command::Optimize { write, json, files } => commands::optimize::run(&files, write, json),
        Command::Pair { json, paths } => commands::pair::run(&paths, json),
        Command::Freshness {
            json,
            timeout,
            d2_args,
            drawio_args,
            plantuml_args,
            paths,
        } => commands::freshness::run(
            &paths,
            commands::freshness::RenderArgs {
                d2: cli::words(&d2_args),
                drawio: cli::words(&drawio_args),
                plantuml: cli::words(&plantuml_args),
            },
            std::time::Duration::from_secs(timeout),
            json,
        ),
    };
    match result {
        Ok(code) => std::process::exit(code),
        Err(err) => {
            eprintln!("diagctl: {err:#}");
            std::process::exit(2);
        }
    }
}
