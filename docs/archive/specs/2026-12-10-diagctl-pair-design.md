# Design: `diagctl pair`

As-built description of the source+SVG pair checks. The decisions that bind it
are in [the decision record](../decisions/2026-12-10-pair-command-and-rules.md).

## Components

- `src/pair.rs` holds what does not depend on the output:
  - `SOURCE_EXTENSIONS` — `d2`, `drawio`, `puml`, in report order.
  - `sources(svg)` — the source files next to an SVG. It lists the directory
    once and compares names exactly, then keeps the regular files. `freshness`
    calls it to find what to re-render.
  - `walk(root)` — the sorted `.svg` files under a directory.
  - `Git` — runs `git -C <dir> ls-files -z --cached -- ':(glob)*'` once per
    directory and keeps the names it prints (the tracked files directly in that
    directory), and `git -C <dir> check-ignore -q -- <name>` for an untracked
    source. git runs with `LC_ALL=C` so that "not a git repository" can be
    recognised in its stderr, and without the `GIT_*_PATHSPECS` variables, which
    would change how `:(glob)*` is read.
  - `GitError` — `git_not_found`, `not_a_repository`, `git_failed`.
- `src/commands/pair.rs` collects the files from the arguments, runs both checks
  per file and prints the text or JSON output.
- `src/output.rs` `checks_summary_line` — the summary line shared with `check`.

## Flow per file

1. `sources(svg)`; a directory that cannot be listed is `read_failed`.
2. The tracked names of the SVG's directory are read, also when there is no
   source, so that a file outside a repository is always an error.
3. `pair-naming` from the number of sources.
4. `source-committed`: each source is looked up in the tracked names; an
   untracked one is tested with `check-ignore`.
5. Both results are printed. With more than one argument, or a directory
   argument, the file path comes first on its own line, as in `check`.

## Output

Text, one line per check: `PASS  [L0] pair-naming  source a.puml`, then the
summary line `N checks: P passed, F failed`. The summary is left out when errors
left nothing to check; a directory without SVG files prints
`0 checks: 0 passed, 0 failed` and exits `0`.

JSON: schema `diagctl/pair/v1`, results as in `check`, summary
`{checks, pass, fail}`.

## Tests

`tests/pair.rs` makes a git repository per test under `CARGO_TARGET_TMPDIR`
(commits with `-c user.email=t@t -c user.name=t`) and removes the `GIT_DIR`
family of variables, which a git hook running the suite would set. The
not-a-repository tests set `GIT_CEILING_DIRECTORIES`, because the temporary
directory is inside the diagctl checkout. Expected paths are built with
`PathBuf` so that `\` on Windows matches. The missing-git test runs on Unix
only, where an empty `PATH` reliably hides git.
