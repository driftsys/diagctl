# Decision: `optimize` reports by default, writes with `--write`, and gates on exact pixel parity

## Context

[#15](https://github.com/driftsys/diagctl/issues/15) asks for a conservative
`optimize` with pixel-diff parity and the exit codes `0` ok, `1` parity failed,
`2` operational error. It does not say what a file that would change returns
when it is not written, how the files are changed, or how tight the parity
tolerance is. `freshness` ([#16](https://github.com/driftsys/diagctl/issues/16))
will run `optimize` on a fresh render and byte-diff it against the committed
SVG, so the output must be deterministic.

## Options

Exit code of a file that would change, without `--write`:

- `1`, as a "not optimized" check (like `cargo fmt --check`). Rejected: #15
  reserves `1` for a parity failure, and the stale-file gate is `freshness`.
- `0`, with the change reported (bytes before and after) and counted in the
  summary. Chosen.

Writing:

- Write by default, `--dry-run` to report. Rejected: the issue names `--write`,
  and a command that rewrites files without being asked surprises users and CI.
- Report by default, rewrite in place with `--write`. Chosen.

Parity tolerance:

- A per-channel or per-pixel tolerance. Rejected: the same renderer draws both
  documents, so a transform that keeps the rendering keeps every byte; any
  tolerance would only hide a real change.
- Exact equality of the premultiplied RGBA pixels. Chosen.

## Decision

- `optimize FILE... [--write] [--json]`. Each file is optimized in memory and
  both forms are rendered with resvg at the SVG's own size and at 2× (at most
  4096 × 4096 pixels, scaled down above that), with the bundled font for text.
  Parity holds when every pixel is equal at both scales.
- Exit `0` when parity holds for every file, whether or not a file would change.
  Exit `1` when parity fails for at least one file. Exit `2` when a file cannot
  be read, parsed or written; the other files are still processed.
- Without `--write` no file is written. With `--write` a file is rewritten in
  place only when it changes and parity holds. A file whose parity fails is
  never written.
- The transform only deletes byte ranges of the source and never rewrites what
  it keeps. The list of deletions and the guards that turn them off are in
  [the design](../specs/2026-12-10-diagctl-optimize-design.md).

## Consequences

- `optimize` cannot be used as a "files are optimized" gate in CI by its exit
  code; the JSON `summary.changed` count or `freshness` serves that need. A
  `--check` flag can be added later without changing these codes.
- Parity only sees what resvg renders: it cannot check `<foreignObject>`
  content, so the optimizer leaves that content alone.
- Exact parity means a transform that changes antialiasing by one level fails.
  No transform in the list can do that, because none changes the rendered tree.

Satisfies: [#15](https://github.com/driftsys/diagctl/issues/15) Related:
[#16](https://github.com/driftsys/diagctl/issues/16),
[2026-11-11 output conventions](../archive/decisions/2026-11-11-display-contract-and-conventions.md)
