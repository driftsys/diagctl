use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "diagctl",
    version = crate::contract::VERSION_LINE,
    about = "Automates the tech-diagramming quality gate",
    after_help = "Examples:
  diagctl check docs/diagrams/*.svg
  diagctl check --target markdown docs/diagrams/*.svg
  diagctl check --json docs/diagrams/*.svg
  diagctl optimize --write docs/diagrams/*.svg
  diagctl pair docs/diagrams
  diagctl freshness docs/diagrams

Documentation: https://github.com/driftsys/diagctl#readme"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Run the diagram quality gate on one or more SVG files
    #[command(after_help = "Examples:
  diagctl check diagram.svg
  diagctl check docs/diagrams/*.svg
  diagctl check --target markdown docs/diagrams/*.svg
  diagctl check --json docs/diagrams/*.svg")]
    Check {
        /// Where the SVG is displayed: inlined in HTML, or through a Markdown image
        #[arg(long, value_enum, default_value_t = Target::Html)]
        target: Target,
        /// Print one JSON object on stdout instead of text
        #[arg(long)]
        json: bool,
        /// Treat REVIEW as a failure (exit 1); no check reports REVIEW yet
        #[arg(long)]
        strict: bool,
        #[arg(required = true, value_name = "FILE")]
        files: Vec<PathBuf>,
    },
    /// Optimize SVG files conservatively, keeping every pixel the same
    #[command(after_help = "Examples:
  diagctl optimize diagram.svg
  diagctl optimize --write docs/diagrams/*.svg
  diagctl optimize --json docs/diagrams/*.svg")]
    Optimize {
        /// Rewrite each file in place when it changes and its pixels stay the same
        #[arg(long)]
        write: bool,
        /// Print one JSON object on stdout instead of text
        #[arg(long)]
        json: bool,
        #[arg(required = true, value_name = "FILE")]
        files: Vec<PathBuf>,
    },
    /// Check that each SVG has exactly one source next to it, tracked by git
    #[command(after_help = "Examples:
  diagctl pair diagram.svg
  diagctl pair docs/diagrams
  diagctl pair --json docs

A directory is walked for *.svg files, in sorted order, without entering
hidden directories, node_modules or target. The source of name.svg is
name.d2, name.drawio or name.puml in the same directory.")]
    Pair {
        /// Print one JSON object on stdout instead of text
        #[arg(long)]
        json: bool,
        #[arg(required = true, value_name = "PATH")]
        paths: Vec<PathBuf>,
    },
    /// Check that each SVG matches a new render of its source
    #[command(after_help = "Examples:
  diagctl freshness diagram.svg
  diagctl freshness docs/diagrams
  diagctl freshness --d2-args '--layout elk' docs/flow.d2

Renders the source with d2, drawio or plantuml, which must be installed,
optimizes the result and compares it with the SVG byte by byte. No file is
changed. DIAGCTL_D2, DIAGCTL_DRAWIO and DIAGCTL_PLANTUML set the path of a
renderer that is not on PATH.

A renderer can read local files and open network connections when the source
asks for it: see the README before you run this on untrusted sources.")]
    Freshness {
        /// Print one JSON object on stdout instead of text
        #[arg(long)]
        json: bool,
        /// Seconds after which a renderer that has not exited is stopped
        #[arg(long, value_name = "SECONDS", default_value_t = 60,
              value_parser = clap::value_parser!(u64).range(1..=86400))]
        timeout: u64,
        /// Options for d2, separated by spaces
        #[arg(
            long,
            value_name = "ARGS",
            default_value = "",
            hide_default_value = true,
            allow_hyphen_values = true
        )]
        d2_args: String,
        /// Options for drawio, separated by spaces
        #[arg(
            long,
            value_name = "ARGS",
            default_value = "",
            hide_default_value = true,
            allow_hyphen_values = true
        )]
        drawio_args: String,
        /// Options for plantuml, separated by spaces
        #[arg(
            long,
            value_name = "ARGS",
            default_value = "",
            hide_default_value = true,
            allow_hyphen_values = true
        )]
        plantuml_args: String,
        #[arg(required = true, value_name = "PATH")]
        paths: Vec<PathBuf>,
    },
}

/// The words of a `--*-args` value.
pub fn words(args: &str) -> Vec<String> {
    args.split_whitespace().map(str::to_string).collect()
}

/// Display target for `check`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Target {
    /// SVG inlined in an HTML page
    Html,
    /// SVG shown through a Markdown image (GitHub, GitLab, mdbook)
    Markdown,
}
