# diagctl

[![crates.io](https://img.shields.io/crates/v/diagctl.svg)](https://crates.io/crates/diagctl)

A single, hermetic, cross-platform CLI that automates the **tech-diagramming**
quality gate — the Phase-2 tooling for the
[metapowers](https://github.com/driftsys/metapowers) diagramming skill family.

> **Status:** `check` runs a deterministic gate of 11 checks (`html`) or 12
> checks (`markdown`) across Layers 0–2 (no vision, near-zero cost). `optimize`
> runs a conservative, pixel-checked pass; `pair` checks that each SVG has one
> committed source; `freshness` checks that each SVG matches its source.

## What it does

One standalone binary with these subcommands. `pair` needs `git`, and
`freshness` needs the renderers:

- **`check`** — the diagram gate. Each check prints `PASS`/`FAIL` with a layer
  tag; exit `0` clean · `1` ≥1 check failed · `2` operational error. It takes
  one or more files; with more than one, each file's path is printed before its
  results. A file that cannot be read or parsed as SVG is reported on stderr,
  the other files are still checked, and the exit code is `2`. The text output
  ends with the line `N checks: P passed, F failed`, counted over every file; it
  is left out when no file could be checked. `PASS` is green and `FAIL` red only
  when stdout is a terminal: a non-empty `NO_COLOR` turns colour off, a
  non-empty `CLICOLOR_FORCE` turns it on when stdout is not a terminal, and
  `NO_COLOR` wins over `CLICOLOR_FORCE`. `--strict` will make a `REVIEW` result
  exit `1`; no check reports `REVIEW` yet, so it has no effect.
  `--target html|markdown` names where the SVG is displayed (default `html`).
  The targets differ in three checks: `html` runs `no-fixed-dimensions`, and
  `markdown` runs `dimensions` in its place; `min-font-size` uses an 8px floor
  in the units of the SVG for `html` and an 11px displayed floor for `markdown`;
  only `markdown` runs `opaque-background`.

  | Check                 | Layer | What it flags                                                                                                                                                                                                                                                                                                                            |
  | --------------------- | ----- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
  | `viewbox-present`     | 0     | root `<svg>` missing a `viewBox`                                                                                                                                                                                                                                                                                                         |
  | `no-fixed-dimensions` | 0     | `html` only: root `<svg>` with fixed `width`/`height`                                                                                                                                                                                                                                                                                    |
  | `dimensions`          | 0     | `markdown` only: no valid `viewBox`, `width`/`height` missing or not px, aspect more than 1 % off the `viewBox`, or width > 800 px                                                                                                                                                                                                       |
  | `contrast`            | 1     | stroke vs background below WCAG 3:1, in any colour scheme (`light-dark()`) that the `style` of the root allows; a transparent background counts as the page                                                                                                                                                                              |
  | `min-stroke-width`    | 1     | hairline strokes below 0.5px                                                                                                                                                                                                                                                                                                             |
  | `font-family`         | 1     | a single, non-generic family (no fallback) set on a `<text>` or `<tspan>` itself; inherited values and style sheets are not read                                                                                                                                                                                                         |
  | `min-font-size`       | 1     | `html`: text below 8px; `markdown`: below 11px after scaling to the displayed width (at most 800 px). Inherited sizes, style sheets and transforms count                                                                                                                                                                                 |
  | `opaque-background`   | 1     | `markdown` only: no opaque `#ffffff` background in the root `<svg>` `style` attribute, and the first painted element is not an opaque `#ffffff` rectangle that covers the whole image. When the `style` of the root allows several colour schemes, each one must have the background                                                     |
  | `aspect-ratio`        | 2     | long/short ratio above 2.5, from `width`/`height` when present, else from the viewBox                                                                                                                                                                                                                                                    |
  | `node-overlap`        | 2     | bounding-box overlap of unrelated nodes. No layout check counts a box as a node when it is drawn more than once at the same place and no text lies wholly inside it (a PlantUML activation bar). `node-overlap` and `edge-node-overlap` also leave out a box without such a text that is at most 10 px wide or high (a PlantUML divider) |
  | `edge-crossings`      | 2     | edge–edge crossings in open whitespace                                                                                                                                                                                                                                                                                                   |
  | `edge-node-overlap`   | 2     | an edge routed through an unrelated node                                                                                                                                                                                                                                                                                                 |
  | `label-overflow`      | 2     | label text clipped at the viewBox edge, or wider than the node that it is drawn on                                                                                                                                                                                                                                                       |

  Layer-2 geometry is computed from the rendered SVG via `usvg` (resolved
  geometry + transforms) with hand-rolled bezier-flattening / segment math — no
  vision, near-zero cost. `label-overflow`, `min-font-size` and, for a thin box
  or one drawn more than once, the other layout checks read the text with an
  embedded metrics font, so the results are the same on every platform.
  `min-font-size` does not read HTML labels (`<foreignObject>`), text in an
  embedded image, or a size that uses `var()`, `calc()`, `rem` or a `@media`
  rule. `usvg` computes some positions wrongly, so results can be wrong for a
  nested `<svg>` with a `transform`, for a `<use>` with a `transform` and a
  `clip-path` that shows a `<symbol>` with visible overflow, and for a `<use>`
  with a `transform` when the root has no `viewBox`, `width` and `height`.

  For a node, `label-overflow` compares the width of a label with the width of
  the filled shapes in the same draw.io cell or in the same group (`<g>`) of the
  drawing. It uses the exact width that PlantUML writes (`textLength`). For
  other text the real font can be narrower than the embedded one, so a label
  fails only when its measured width is more than 1.5 times the width of the
  node. A result without a fault says how many labels were compared. The check
  does not see every label that is too wide:

  - A label must cross the middle of its box from left to right, and half of its
    height must lie on the box. A label beside, above or below the box is not
    compared, and one on the edge can be.
  - Rotated labels, HTML labels and labels of lines are not compared.
  - Labels that have no group with their box are not compared: notes in a
    PlantUML sequence diagram, activity diagrams, mind maps, and a drawing whose
    only content is one group. Nor is a box that covers at least 95% of the
    image.
  - The background colour of a draw.io label counts as a part of its box. A
    block arrow (`flexArrow`) with a label without background counts as a box,
    and can fail although it looks right.

- **`optimize`** — a conservative SVGO-style pass that keeps every pixel.
  `diagctl optimize FILE... [--write]` deletes only what no renderer reads and
  copies everything else byte for byte. It deletes a byte order mark, the XML
  declaration (UTF-8 only), the DOCTYPE (without internal subset), comments (not
  legal `<!--! -->` or PlantUML `<!--SRC=[...]-->` ones), `<metadata>`,
  Inkscape/Sodipodi elements and attributes, empty attribute-less
  `<g>`/`<defs>`, and whitespace between tags outside text and around the root
  element. The output ends with one newline. A file with a `<script>` or a
  DOCTYPE with an internal subset is left unchanged, and `<foreignObject>`,
  elements from other namespaces and CSS that depends on the document structure
  turn off some of these deletions. `viewBox`, `<title>`, `<desc>`, ids, styles,
  path data, numbers and text are never touched, and a second run changes
  nothing. Both forms are rendered with resvg at 1× and 2× and must be
  pixel-identical (exact, no tolerance); a render larger than 4096 × 4096 pixels
  in area is scaled down to that area. Each file that could be processed prints
  `PASS` or `FAIL`, with its size before and after when it changes; when there
  is at least one, the output ends with
  `N files: P passed, F failed, C would change`, or with `W written` in place of
  `C would change` when `--write` is given. Without `--write` nothing is
  written; with it a file is rewritten in place only when it changes and parity
  holds. Exit `0` parity holds (also when files would change) · `1` parity
  failed for ≥1 file · `2` a file could not be read, parsed or written. Design:
  [docs/archive/specs/2026-12-10-diagctl-optimize-design.md](docs/archive/specs/2026-12-10-diagctl-optimize-design.md);
  decision:
  [docs/archive/decisions/2026-12-10-optimize-report-write-and-parity.md](docs/archive/decisions/2026-12-10-optimize-report-write-and-parity.md).
- **`pair`** — the source+SVG pair, a repository check outside the SVG checks.
  `diagctl pair PATH...` runs two Layer-0 checks on each SVG file, and on each
  SVG file found under a directory argument:

  | Check              | Layer | What it flags                                                                                        |
  | ------------------ | ----- | ---------------------------------------------------------------------------------------------------- |
  | `pair-naming`      | 0     | `name.svg` without exactly one source next to it: `name.d2`, `name.drawio` or `name.puml`            |
  | `source-committed` | 0     | a source that git does not track (untracked or ignored; a staged source counts), or no source at all |

  An SVG with no source fails both checks; one with two sources fails
  `pair-naming`. Source names must match exactly, also on a case-insensitive
  filesystem. A directory is walked for `*.svg` files (lowercase extension) in
  path order, without entering hidden directories (such as `.git`),
  `node_modules`, `target` or symbolic links to directories. Output is as for
  `check`: a header per file when there is more than one argument or a
  directory, `PASS`/`FAIL` lines and the `N checks: P passed, F failed` summary.
  Git is run as the `git` command, which must be on `PATH`. Exit `0` clean · `1`
  ≥1 check failed · `2` a path cannot be read, a file is not `.svg`, a file is
  outside a git work tree, or git cannot be run. Decision:
  [docs/archive/decisions/2026-12-10-pair-command-and-rules.md](docs/archive/decisions/2026-12-10-pair-command-and-rules.md);
  design:
  [docs/archive/specs/2026-12-10-diagctl-pair-design.md](docs/archive/specs/2026-12-10-diagctl-pair-design.md).
- **`freshness`** — checks that each SVG still matches its source.
  `diagctl freshness PATH...` renders the source again, runs `optimize` on the
  result and compares it with the SVG byte by byte. A path is an SVG, a source
  or a directory, which is walked as for `pair`. No file is changed. Each SVG
  that could be compared gets `PASS` (fresh) or `FAIL` (stale, with a command
  for a POSIX shell that writes it again). `SKIP` is an SVG that was found in a
  directory and has no source; `pair` fails it. The output ends with
  `N files: F fresh, S stale, K skipped`. A file that could not be compared is
  reported as an error instead. Exit `0` nothing stale · `1` ≥1 SVG stale · `2`
  a file could not be compared.

  | Source    | Renderer   | Path, when not on `PATH` | Options           |
  | --------- | ---------- | ------------------------ | ----------------- |
  | `.d2`     | `d2`       | `DIAGCTL_D2`             | `--d2-args`       |
  | `.drawio` | `drawio`   | `DIAGCTL_DRAWIO`         | `--drawio-args`   |
  | `.puml`   | `plantuml` | `DIAGCTL_PLANTUML`       | `--plantuml-args` |

  - **Options.** An SVG does not record the options it was rendered with. Pass
    them, for example `--drawio-args "--svg-theme light"`; without them the SVG
    is stale. The value is split at spaces, without quoting. For D2, options in
    the source (`vars: d2-config`) need no argument.
  - **Versions.** Use one renderer version and one operating system, because
    both can change the result, and so can the installed fonts. An SVG that
    records another D2 version is an error (exit `2`). draw.io and PlantUML
    record no version, so there it can be stale.
  - **Line endings.** git can change them on Windows; set `*.svg -text` in
    `.gitattributes`.
  - **Time limit.** `--timeout SECONDS` (default 60) stops a renderer that does
    not exit. Ctrl-C stops the renderer too; on Windows, a temporary directory
    `diagctl-*` then stays.
  - **Limits.** Only the first page of a draw.io file, or of a PlantUML diagram
    with `newpage`, is rendered. A PlantUML file must hold one diagram, and a D2
    file with several boards needs `--target` in `--d2-args`.
  - **Untrusted sources.** A source can make its renderer read local files and
    open network connections. In CI, check pull requests from other people only
    in a job without secrets, started by `pull_request` and not
    `pull_request_target`. PlantUML can be restricted with its
    `PLANTUML_SECURITY_PROFILE` variable.

  Decision:
  [docs/archive/decisions/2026-12-25-freshness-compares-bytes.md](docs/archive/decisions/2026-12-25-freshness-compares-bytes.md).

With `--json`, every command prints one pretty-printed JSON object on stdout,
also when there are errors (the envelope of tblctl
[AD-0005](https://github.com/driftsys/tblctl/blob/main/docs/decisions/0005-json-envelope-and-human-output.md)):

```json
{
  "schema": "diagctl/check/v1",
  "results": [
    {
      "file": "a.svg",
      "check": "viewbox-present",
      "layer": 0,
      "status": "pass",
      "detail": "root <svg> has a viewBox"
    }
  ],
  "summary": { "checks": 1, "pass": 1, "fail": 0 },
  "errors": []
}
```

- `results`: for `check`, one object per check per file, in the order of the
  text output. `status` is `pass` or `fail`. For `optimize`, one object per
  file, `{file, status, changed, written, bytes_before, bytes_after, detail}`.
  For `pair`, as for `check`, with `check` `pair-naming` or `source-committed`.
  For `freshness`, one object per SVG,
  `{file, source, renderer, renderer_version, status, detail, regenerate}`, with
  `status` `pass`, `fail` or `skip`. A skipped SVG has no `source`, `renderer`
  or `renderer_version`, and only a stale SVG has `regenerate`.
- `summary`: for `check` and `pair`, `{checks, pass, fail}`; for `optimize`,
  `{files, pass, fail, changed, written}`; for `freshness`,
  `{files, pass, fail, skip}`.
- `errors`: one object per operational error, with a stable `code`, a `message`
  and, when the error is about one file, `file`. The codes are `read_failed`
  (including a file that is not UTF-8 text), `parse_failed`, `write_failed`
  (`optimize --write`), `not_svg`, `not_a_repository`, `git_failed` and
  `git_not_found` (`pair`; the last has no `file`), and for `freshness`
  `unsupported_file`, `no_source`, `ambiguous_source`, `no_svg`,
  `renderer_not_found`, `renderer_failed`, `renderer_timeout` and
  `renderer_version_mismatch`. Each error is also printed on stderr as
  `diagctl: <message>`.
- The exit codes are the same as in text mode. Argument errors (an unknown flag,
  a missing `FILE` argument) are printed by the argument parser as text, with
  exit 2 and no JSON.

It **reimplements** these checks in one binary rather than gluing svgo / svglint
/ xmllint / contrast tools together — so consumers get a single gate.

## Install

From the latest GitHub release (macOS, Linux; checksum-verified):

```sh
curl -fsSL https://raw.githubusercontent.com/driftsys/diagctl/main/install.sh | sh
```

Windows (PowerShell):

```powershell
irm https://raw.githubusercontent.com/driftsys/diagctl/main/install.ps1 | iex
```

`DIAGCTL_INSTALL_DIR` (default `~/.local/bin`) and `DIAGCTL_VERSION` (default
latest) override the defaults.

Manual download:

```sh
gh release download -R driftsys/diagctl -p 'diagctl-<target>*'
```

From source:

```sh
cargo install diagctl
```

## Agent skill

[`skills/diagctl/SKILL.md`](skills/diagctl/SKILL.md) tells a coding agent when
to run `diagctl` and how to fix each failure. To use it in a project, copy the
`skills/diagctl` directory into the skills directory of your agent, for example
`.claude/skills/` for Claude Code.

## Relationship to metapowers

The Phase-1 tech-diagramming skills do this gate by hand (skill self-check +
human review). `diagctl` makes Layers 0–2 deterministic and automatable in CI —
**additive, never a blocker**. The complementary _vision_ self-check (judgment
calls geometry can't score) is tracked separately in
[metapowers#38](https://github.com/driftsys/metapowers/issues/38).

## Stack

**Rust.** The deciding fork (metapowers#14) was `optimize` (SVGO) — JS-native,
no proven Rust port. diagctl does not port SVGO: it runs a small, conservative
set of deletions and proves each result with a resvg pixel diff, which
neutralises Rust's only weakness. Everything load-bearing favours Rust: the
Layer-2 geometry checks build on `usvg`/`resvg` (resolved geometry + transforms)
with hand-rolled bezier/segment math (no heavy geometry dep), and a static
binary is ~2–8 MB vs `deno compile`'s ~80–100 MB.

## Build, test, run

Requires a Rust toolchain; `rust-toolchain.toml` pins the version. Each gate is
a `just` recipe, and CI runs the gate recipes. CI also cross-compiles the musl
release targets with `cargo zigbuild`.

```bash
just                   # list recipes
just build             # full local gate (toolchain, prim, fmt, compile, test, clippy, shellcheck, install test)
just verify            # commit-message lint + full gate, before opening a PR
cargo run -- check path/to/*.svg         # exit 0 pass / 1 fail / 2 error
cargo run -- pair docs/                  # source+SVG pairs, same exit codes
cargo run -- freshness docs/             # render again and compare, same exit codes
```

`check` runs eleven checks from the table above for `html` and twelve for
`markdown`. The tests of `freshness` use a fake renderer; `just test-renderers`
runs it with the real ones, which must be installed.

## License

MIT © driftsys — see [LICENSE](LICENSE).

<!-- git-std:bootstrap -->

## Post-clone setup

Run `./bootstrap` after `git clone` or `git worktree add`.
