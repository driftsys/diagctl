//! Runs the external renderers (D2, PlantUML, draw.io) for `freshness`.
//!
//! No shell is involved. A renderer draws in the directory of the source, so
//! that relative includes resolve, and is told to write its result to a new
//! temporary directory.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// The program that renders one kind of source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Renderer {
    D2,
    Drawio,
    Plantuml,
}

/// Why a renderer gave no usable output.
#[derive(Debug)]
pub enum RenderError {
    /// The program could not be found.
    NotFound(Renderer),
    /// The program did not exit within the time limit and was stopped.
    Timeout(Renderer, Duration),
    /// The program could not be run, failed, or wrote no output.
    Failed(Renderer, String),
    /// diagctl was asked to end, and stopped the program.
    Interrupted(Renderer),
}

impl RenderError {
    /// The stable error code reported in the JSON envelope.
    pub fn code(&self) -> &'static str {
        match self {
            RenderError::NotFound(_) => "renderer_not_found",
            RenderError::Timeout(..) => "renderer_timeout",
            RenderError::Failed(..) => "renderer_failed",
            RenderError::Interrupted(_) => "interrupted",
        }
    }
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RenderError::NotFound(r) => write!(
                f,
                "cannot find {}: install it from {} or set {} to its path",
                r.program(),
                r.install_url(),
                r.variable()
            ),
            RenderError::Timeout(r, limit) => write!(
                f,
                "{} did not exit within {} s and was stopped (see --timeout)",
                r.program(),
                limit.as_secs()
            ),
            RenderError::Failed(r, why) => write!(f, "{} failed: {why}", r.program()),
            RenderError::Interrupted(r) => write!(f, "{} was stopped", r.program()),
        }
    }
}

impl Renderer {
    /// The renderer of `source`, by its extension.
    pub fn of(source: &Path) -> Option<Renderer> {
        match source.extension()?.to_str()? {
            "d2" => Some(Renderer::D2),
            "drawio" => Some(Renderer::Drawio),
            "puml" => Some(Renderer::Plantuml),
            _ => None,
        }
    }

    /// The command name looked up on `PATH`.
    pub fn program(self) -> &'static str {
        match self {
            Renderer::D2 => "d2",
            Renderer::Drawio => "drawio",
            Renderer::Plantuml => "plantuml",
        }
    }

    /// The environment variable that replaces the `PATH` lookup.
    fn variable(self) -> &'static str {
        match self {
            Renderer::D2 => "DIAGCTL_D2",
            Renderer::Drawio => "DIAGCTL_DRAWIO",
            Renderer::Plantuml => "DIAGCTL_PLANTUML",
        }
    }

    /// The option of `freshness` that passes options to the renderer.
    pub fn args_option(self) -> &'static str {
        match self {
            Renderer::D2 => "--d2-args",
            Renderer::Drawio => "--drawio-args",
            Renderer::Plantuml => "--plantuml-args",
        }
    }

    fn install_url(self) -> &'static str {
        match self {
            Renderer::D2 => "https://d2lang.com/tour/install",
            Renderer::Drawio => "https://github.com/jgraph/drawio-desktop/releases",
            Renderer::Plantuml => "https://plantuml.com/starting",
        }
    }

    /// The program to run. A path in the variable is made absolute, because
    /// the renderer runs in another directory.
    fn command(self) -> io::Result<Command> {
        Ok(match std::env::var_os(self.variable()) {
            Some(path) if !path.is_empty() => Command::new(std::path::absolute(path)?),
            _ => Command::new(self.program()),
        })
    }

    /// The version that the installed program reports, without a leading `v`.
    /// `args` are the options for rendering.
    pub fn version(self, args: &[String], limit: Duration) -> Result<String, RenderError> {
        let dir = self.temp_dir()?;
        let mut cmd = self.command().map_err(|e| self.failed(e))?;
        cmd.arg(match self {
            Renderer::Plantuml => "-version",
            _ => "--version",
        });
        // Chromium does not start for root without this option.
        cmd.args(args.iter().filter(|a| *a == "--no-sandbox"));
        cmd.stdin(Stdio::null());
        let out = self.run(cmd, &dir, limit)?;
        parse_version(&String::from_utf8_lossy(&out))
            .ok_or_else(|| RenderError::Failed(self, "it reports no version".to_string()))
    }

    /// Renders `source` with the extra options `args` and returns the SVG.
    pub fn render(
        self,
        source: &Path,
        args: &[String],
        limit: Duration,
    ) -> Result<String, RenderError> {
        let dir = self.temp_dir()?;
        let out_file = dir.0.join("out.svg");
        let name = source.file_name().unwrap_or_default();
        // "./" keeps a name that starts with "-" from being read as an option.
        let mut input = OsString::from("./");
        input.push(name);
        let mut cmd = self.command().map_err(|e| self.failed(e))?;
        cmd.current_dir(crate::pair::parent(source));
        cmd.stdin(Stdio::null());
        match self {
            Renderer::D2 => {
                cmd.args(args).arg(input).arg("-");
            }
            Renderer::Drawio => {
                cmd.args(["-x", "-f", "svg"]).args(args);
                cmd.arg("-o").arg(&out_file).arg(input);
            }
            Renderer::Plantuml => {
                // Without -pipe, the output name can come from the source.
                // -filename gives the source its name for %filename().
                cmd.args(["-tsvg", "-charset", "UTF-8", "-pipe", "-filename"]);
                cmd.arg(name).args(args);
                cmd.stdin(File::open(source).map_err(|e| self.failed(e))?);
            }
        }
        let stdout = self.run(cmd, &dir, limit)?;
        let svg = if self == Renderer::Drawio {
            // draw.io also exits 0 when it could not export.
            std::fs::read(&out_file)
                .map_err(|_| RenderError::Failed(self, "it wrote no SVG".to_string()))?
        } else {
            stdout
        };
        if svg.is_empty() {
            return Err(RenderError::Failed(self, "it wrote no SVG".to_string()));
        }
        String::from_utf8(svg)
            .map_err(|_| RenderError::Failed(self, "its output is not UTF-8".to_string()))
    }

    /// The commands for a POSIX shell that write the SVG of `source` again.
    pub fn regenerate(self, source: &Path, args: &[String]) -> String {
        let name = source.file_name().unwrap_or_default();
        let svg = Path::new(name).with_extension("svg");
        let (input, output) = (quote(&dotted(name)), quote(&dotted(svg.as_os_str())));
        let args: String = args
            .iter()
            .map(|a| format!(" {}", quote(OsStr::new(a))))
            .collect();
        let program = match std::env::var_os(self.variable()) {
            Some(path) if !path.is_empty() => quote(
                std::path::absolute(&path)
                    .unwrap_or(path.into())
                    .as_os_str(),
            ),
            _ => self.program().to_string(),
        };
        let render = match self {
            Renderer::D2 => format!("{program}{args} {input} {output}"),
            Renderer::Drawio => format!("{program} -x -f svg{args} -o {output} {input}"),
            Renderer::Plantuml => {
                // A failure must not leave an empty SVG behind.
                let new = quote(&dotted(
                    Path::new(name).with_extension("svg.new").as_os_str(),
                ));
                format!(
                    "{program} -tsvg -charset UTF-8 -pipe -filename {}{args} < {input} > {new} && mv {new} {output}",
                    quote(name)
                )
            }
        };
        let dir = crate::pair::parent(source);
        let cd = if dir == Path::new(".") {
            String::new()
        } else {
            format!("cd {} && ", quote(&dotted(dir.as_os_str())))
        };
        format!("{cd}{render} && diagctl optimize --write {output}")
    }

    fn failed(self, err: io::Error) -> RenderError {
        RenderError::Failed(self, err.to_string())
    }

    fn temp_dir(self) -> Result<TempDir, RenderError> {
        TempDir::new().map_err(|e| self.failed(e))
    }

    /// Runs `cmd` to its end and returns its stdout. The output goes to files,
    /// not to pipes, so that a helper process that stays alive cannot block
    /// the read.
    fn run(self, mut cmd: Command, dir: &TempDir, limit: Duration) -> Result<Vec<u8>, RenderError> {
        let (out, err) = (dir.0.join("stdout"), dir.0.join("stderr"));
        cmd.stdout(File::create(&out).map_err(|e| self.failed(e))?);
        cmd.stderr(File::create(&err).map_err(|e| self.failed(e))?);
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
        let mut child = cmd.spawn().map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => RenderError::NotFound(self),
            _ => self.failed(e),
        })?;
        let status =
            wait(&mut child, limit)
                .map_err(|e| self.failed(e))?
                .ok_or(match interrupted() {
                    Some(_) => RenderError::Interrupted(self),
                    None => RenderError::Timeout(self, limit),
                })?;
        if !status.success() {
            let stderr = std::fs::read(&err).unwrap_or_default();
            let text = excerpt(&String::from_utf8_lossy(&stderr));
            return Err(RenderError::Failed(self, format!("{status}: {text}")));
        }
        std::fs::read(&out).map_err(|e| self.failed(e))
    }
}

/// The signal that asked diagctl to end, or 0.
static SIGNAL: AtomicI32 = AtomicI32::new(0);

/// The signal that asked diagctl to end, after [`catch_signals`].
pub fn interrupted() -> Option<i32> {
    Some(SIGNAL.load(Ordering::Relaxed)).filter(|&signal| signal != 0)
}

/// Makes Ctrl-C and similar signals stop the renderer first. It runs in its
/// own process group, so it does not get the signal from the terminal. On
/// Windows it does, and nothing is needed.
pub fn catch_signals() {
    #[cfg(unix)]
    {
        extern "C" fn note(signal: libc::c_int) {
            SIGNAL.store(signal, Ordering::Relaxed);
        }
        let handler = note as extern "C" fn(libc::c_int) as libc::sighandler_t;
        for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
            // SAFETY: the handler only stores to an atomic, which is
            // async-signal-safe. A signal that was ignored stays ignored.
            unsafe {
                if libc::signal(signal, handler) == libc::SIG_IGN {
                    libc::signal(signal, libc::SIG_IGN);
                }
            }
        }
    }
}

/// Waits for `child`. After `limit`, or when diagctl is asked to end, stops it
/// with its child processes and returns `None`.
fn wait(child: &mut Child, limit: Duration) -> io::Result<Option<ExitStatus>> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if start.elapsed() >= limit || interrupted().is_some() {
            kill_tree(child);
            child.wait()?;
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(unix)]
fn kill_tree(child: &mut Child) {
    // SAFETY: kill takes no pointers. The child leads its own process group
    // and has not been waited for, so its id cannot belong to another group.
    unsafe {
        libc::kill(-(child.id() as libc::pid_t), libc::SIGKILL);
    }
}

#[cfg(not(unix))]
fn kill_tree(child: &mut Child) {
    let _ = Command::new("taskkill")
        .args(["/T", "/F", "/PID", &child.id().to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
}

/// The first word that starts with a digit, after an optional `v`:
/// "PlantUML version 1.2025.7 (...)" gives "1.2025.7".
fn parse_version(text: &str) -> Option<String> {
    text.split_whitespace()
        .map(|word| word.strip_prefix('v').unwrap_or(word))
        .find(|word| word.starts_with(|c: char| c.is_ascii_digit()))
        .map(str::to_string)
}

/// The first lines of a message on one line, without control characters: the
/// text can come from an untrusted source.
fn excerpt(text: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let line = lines[..lines.len().min(3)].join(" / ");
    printable(&line).chars().take(300).collect()
}

/// `text` without control characters, which could change the terminal or add
/// a line that looks like a result.
pub fn printable(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

/// `name` with "./" before it when it starts with "-".
pub fn dotted(name: &OsStr) -> OsString {
    if name.to_string_lossy().starts_with('-') {
        let mut dotted = OsString::from("./");
        dotted.push(name);
        dotted
    } else {
        name.to_os_string()
    }
}

/// `word` as one word of a POSIX shell.
pub fn quote(word: &OsStr) -> String {
    let word = word.to_string_lossy();
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_./=:,+@%".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        word.into_owned()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

/// The number of the next temporary directory of this process.
static NEXT: AtomicU32 = AtomicU32::new(0);

/// A new directory that only the user can enter, removed when dropped.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> io::Result<TempDir> {
        loop {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!("diagctl-{}-{n}", std::process::id()));
            // Fails when the path exists, so that nobody can prepare it.
            #[cfg(unix)]
            let created = {
                use std::os::unix::fs::DirBuilderExt;
                std::fs::DirBuilder::new().mode(0o700).create(&path)
            };
            #[cfg(not(unix))]
            let created = std::fs::create_dir(&path);
            match created {
                Ok(()) => return Ok(TempDir(std::path::absolute(path)?)),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
                Err(err) => return Err(err),
            }
        }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_the_first_word_with_a_leading_digit() {
        for (text, version) in [
            ("0.7.1\n", Some("0.7.1")),
            ("v0.7.1\n", Some("0.7.1")),
            (
                "PlantUML version 1.2025.7 (Mon Sep 08)\n(GPL)",
                Some("1.2025.7"),
            ),
            ("", None),
            ("version unknown", None),
        ] {
            assert_eq!(parse_version(text).as_deref(), version, "{text:?}");
        }
    }

    #[test]
    fn excerpt_is_short_and_has_no_control_characters() {
        assert_eq!(excerpt("a\n\n\x1b[31mb\nc\nd"), "a / [31mb / c");
        assert_eq!(excerpt("a\rb\x07c\u{9b}d"), "abcd");
        assert_eq!(excerpt(&"x".repeat(1000)).len(), 300);
    }

    #[test]
    fn quote_protects_every_character_that_a_shell_reads() {
        assert_eq!(quote(OsStr::new("a-b_c.d2")), "a-b_c.d2");
        for c in " $`\"\\;&|<>()*?[]{}~#!\n\u{e9}".chars() {
            let word = format!("a{c}b");
            assert_eq!(quote(OsStr::new(&word)), format!("'{word}'"));
        }
        assert_eq!(quote(OsStr::new("")), "''");
    }

    #[test]
    fn a_temporary_directory_is_new_and_private() {
        let next = NEXT.load(Ordering::Relaxed);
        let planted: Vec<PathBuf> = (next..next + 3)
            .map(|n| std::env::temp_dir().join(format!("diagctl-{}-{n}", std::process::id())))
            .collect();
        for path in &planted {
            std::fs::create_dir(path).unwrap();
        }
        let dir = TempDir::new().unwrap();
        for path in &planted {
            std::fs::remove_dir(path).unwrap();
        }
        assert!(dir.0.is_dir() && !planted.contains(&dir.0));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&dir.0).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
    }

    #[test]
    fn regenerate_protects_a_leading_dash() {
        let command = Renderer::D2.regenerate(Path::new("-d/a.d2"), &[]);
        assert!(command.starts_with("cd ./-d && "), "{command}");
    }

    #[test]
    fn regenerate_names_the_directory_and_quotes_names() {
        let args = ["--theme".to_string(), "0".to_string()];
        assert_eq!(
            Renderer::D2.regenerate(Path::new("docs/a.d2"), &args),
            "cd docs && d2 --theme 0 a.d2 a.svg && diagctl optimize --write a.svg"
        );
        assert_eq!(
            Renderer::Drawio.regenerate(Path::new("-a.drawio"), &[]),
            "drawio -x -f svg -o ./-a.svg ./-a.drawio && diagctl optimize --write ./-a.svg"
        );
        assert_eq!(
            Renderer::Plantuml.regenerate(Path::new("it's/a b.puml"), &[]),
            r"cd 'it'\''s' && plantuml -tsvg -charset UTF-8 -pipe -filename 'a b.puml' < 'a b.puml' > 'a b.svg.new' && mv 'a b.svg.new' 'a b.svg' && diagctl optimize --write 'a b.svg'"
        );
    }
}
