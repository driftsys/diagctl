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
    /// (not yet implemented) Re-render and byte-diff freshness check
    #[command(after_help = "Examples:
  diagctl freshness diagram.svg")]
    Freshness {
        /// Print one JSON object on stdout instead of text
        #[arg(long)]
        json: bool,
        file: PathBuf,
    },
}

/// Display target for `check`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Target {
    /// SVG inlined in an HTML page
    Html,
    /// SVG shown through a Markdown image (GitHub, GitLab, mdbook)
    Markdown,
}
