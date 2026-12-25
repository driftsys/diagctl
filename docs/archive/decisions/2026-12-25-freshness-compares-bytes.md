# Decision: `freshness` renders the source again and compares bytes

## Context

[#16](https://github.com/driftsys/diagctl/issues/16) asks for a command that
reports a committed SVG that no longer matches its source. The renderers stay
external programs. The same source can give another SVG with another renderer
version, other options or other fonts, and an SVG does not record its options.
Only D2 records its version (`data-d2-version`).

## Options

Comparison:

- Pixels. Rejected: resvg does not draw every element (`<foreignObject>`), and a
  tolerance can report a stale SVG as fresh.
- Exact bytes after `optimize`. Chosen. draw.io puts a random id (`ge-svg-...`)
  on the root of each export; in the new render it is replaced by the id of the
  committed SVG.

An SVG rendered by another D2 version:

- Stale. Rejected: the source may not have changed, and the comparison cannot
  tell.
- An error. Chosen. PlantUML and draw.io record no version, so there another
  version can show as stale; the report names the installed version.

Render options:

- Guess them, or use the options that the diagctl skill recommends. Rejected:
  the SVG does not hold them, and a hidden default is hard to explain.
- The defaults of the renderer, and `--d2-args`, `--drawio-args` and
  `--plantuml-args`. Chosen. Missing options give stale, never fresh.

An SVG without a source in a directory:

- An error. Rejected: a tree with one SVG drawn by hand could never pass.
- A visible `SKIP`. Chosen. `pair` is the check that fails it. An SVG that is
  named as an argument and has no source is an error.

Untrusted sources:

- Turn off file and network access. Rejected: only PlantUML has such a setting,
  and a partial default would suggest safety that is not there.
- Document what a source can do and how to run the command. Chosen.

## Decision

- `diagctl freshness [--json] [--timeout SECONDS] [--*-args ARGS] PATH...`. A
  path is an SVG, a source or a directory. Git is not used: the SVG on disk is
  compared.
- The renderer runs without a shell, in the directory of the source. Its output
  goes to a new temporary directory; no file of the user is changed.
- A renderer that does not exit within the limit (60 s by default) is stopped
  with its process group (Unix) or process tree (Windows), and its output is not
  used. On Unix, SIGINT, SIGTERM and SIGHUP stop it in the same way.
- Exit `0` fresh, `1` stale, `2` for any file that could not be compared.

## Consequences

- Fonts are part of the result for PlantUML and draw.io, so an SVG rendered on
  one operating system can be stale on another. Render and check in the same
  environment.
- The tests use a fake renderer. A separate CI job runs the real renderers at
  pinned versions.
