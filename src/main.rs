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
        Command::Freshness { json, file } => commands::freshness::run(&file, json),
    };
    match result {
        Ok(code) => std::process::exit(code),
        Err(err) => {
            eprintln!("diagctl: {err:#}");
            std::process::exit(2);
        }
    }
}
