# Decision: source+SVG pairs are checked by a `pair` command

## Context

[#17](https://github.com/driftsys/diagctl/issues/17) asks for two checks of a
diagram SVG in a repository: `pair-naming` (`name.svg` has exactly one source
sibling) and `source-committed` (git tracks the source). They must work on one
file and on a directory walk, report PASS/FAIL per file with the exit codes
`0`/`1`/`2`, and sit outside the `usvg` check registry. `freshness`
([#16](https://github.com/driftsys/diagctl/issues/16)) will use the same source
discovery. The issue does not say where the checks are run from, what an SVG
with no source or two sources gives, which files a walk visits or how git is
asked.

## Options

Command surface:

- Two more checks in `check`, always on. Rejected: every `check` run would need
  git and would fail for an SVG outside a repository or without a source (all
  test fixtures, a file being drafted), changing what `check` means today.
- Two more checks in `check` behind a flag, with directory arguments added to
  `check`. Rejected: `check` parses every file as SVG and reports a parse
  failure as an error, while these checks need no parse; the flag would change
  which arguments `check` accepts and when it needs git.
- A `pair` command. Chosen. Its results have the same shape as `check` results
  (`{file, check, layer, status, detail}`, layer `0`, as #2 lists the pair under
  Layer-0/1 conformance), so a consumer can merge the two envelopes.

Source discovery for an SVG with no source:

- Pass, as "nothing to pair". Rejected: the rule is that every diagram SVG has
  its source; an SVG drawn by hand has no place in a docs tree checked by
  diagctl.
- Fail. Chosen.

Git access:

- A git library (`git2`, `gix`). Rejected: `git2` links C code and `gix` adds
  many crates to the static musl builds.
- The `git` command line. Chosen. One `git ls-files` per directory, and one
  `git check-ignore` per untracked source to tell an ignored source from a new
  one.

## Decision

- `diagctl pair [--json] PATH...`. A file argument must have the `.svg`
  extension (otherwise error `not_svg`). A directory argument is walked for
  files whose extension is `svg` (lowercase), without entering hidden
  directories (a name that starts with `.`, such as `.git`), `node_modules`,
  `target` or symbolic links to directories. The files found are sorted by path
  component by component, so the order is the same on every platform. The
  directory given is always entered.
- The sources of `name.svg` are `name.d2`, `name.drawio` and `name.puml` in the
  same directory, regular files, with the name matched exactly (also on a
  case-insensitive filesystem). `src/pair.rs` `sources` returns them for
  `freshness`.
- `pair-naming`: PASS with one source. FAIL with none (the detail lists the
  three expected names) or with more than one (the detail lists them).
- `source-committed`: PASS when every source is in the git index
  (`git
  ls-files`), so a staged source counts. FAIL when a source is untracked
  or ignored, naming which, or when there is no source. Every file gets both
  results.
- Exit `0` when every check passes, `1` when one fails, `2` on an operational
  error: a path that cannot be read (`read_failed`), a non-SVG file (`not_svg`),
  a file outside a git work tree (`not_a_repository`, checked for every file,
  also one without a source), git failing (`git_failed`) or git missing
  (`git_not_found`, which stops the run). Other files are still checked after a
  per-file error.
- No `--strict`: no pair check reports REVIEW (as decided for `check` only).

## Consequences

- `pair` needs git on `PATH` and a work tree; CI runners have both.
- A source ignored by `.gitignore` but force-added is tracked and passes.
- More source formats (Mermaid, Graphviz) are one entry in `SOURCE_EXTENSIONS`;
  adding one can turn a passing pair into a two-source failure.

Satisfies: [#17](https://github.com/driftsys/diagctl/issues/17) Related:
[#16](https://github.com/driftsys/diagctl/issues/16),
[#2](https://github.com/driftsys/diagctl/issues/2),
[2026-11-11 output conventions](2026-11-11-display-contract-and-conventions.md)
