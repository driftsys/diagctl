# Design: `diagctl optimize`

As-built description of the conservative optimizer and its pixel-parity gate.
The decisions that bind it are in
[the decision record](../decisions/2026-12-10-optimize-report-write-and-parity.md).

## Components

- `src/optimize.rs` (`optimize`) turns the SVG source into its optimized form.
  It is a pure function of the source text, so `freshness` can reuse it.
- `src/parity.rs` (`compare`) renders two SVG documents with resvg and compares
  the pixels.
- `src/commands/optimize.rs` loads each file, runs both, prints the result and
  writes the file with `--write`.
- `src/svg.rs` (`bundled_font_options`) gives the usvg options with the bundled
  font, shared with the `label-overflow` check.

## Transform

The source is parsed with roxmltree (DTDs allowed, as in usvg) only to find byte
ranges. The output is the source with some ranges deleted: kept bytes are copied
as they are, so attribute values, quotes, attribute order, text, CDATA,
character references, path data, ids and styles never change. Nothing is added
except one final newline.

Deleted:

1. The XML declaration when it names no encoding or UTF-8; a declaration of
   another encoding is kept. A UTF-8 byte order mark.
2. A DOCTYPE without an internal subset.
3. Comments, except inside `<style>` and `<script>`, legal comments that start
   with `!` (`<!--! ... -->`, the SVGO convention) and PlantUML source comments
   (`<!--SRC=[...]-->`).
4. `<metadata>` elements.
5. Elements and attributes in the Inkscape and Sodipodi namespaces, and the
   `xmlns:` declarations of those two namespaces, except a declaration still
   used inside foreign content, which is kept.
6. `<g>` and `<defs>` elements with no attributes and nothing left inside after
   the other deletions (checked bottom-up, so nested empty groups go too). The
   root element is never deleted.
7. Whitespace-only text between tags. Text that contains a character reference
   or a CDATA section is not whitespace-only.
8. Whitespace before and after the root element. The output ends with one
   newline.

Kept, always: the root element and its attributes (`viewBox`, `width`, `height`,
`xmlns:*` of other namespaces, also when unused), `<title>`, `<desc>`,
processing instructions (for example `<?plantuml-src ...?>`), every attribute
outside the two editor namespaces, and every number as written.

Not done (unlike SVGO): merging or converting paths, shortening numbers,
removing or renaming ids, inlining or minifying styles, collapsing groups that
have attributes, removing unused namespace declarations or default attribute
values.

## Guards

- A DOCTYPE with an internal subset: the file is returned unchanged, because its
  entities can expand to markup.
- A `<script>` element: the file is returned unchanged.
- Inside `<text>`, `<tspan>`, `<textPath>`, `<tref>`, `<style>`, `<script>`,
  `<title>` and `<desc>`, and under `xml:space="preserve"`, whitespace is kept
  (comments are still deleted, except in `<style>` and `<script>`).
- Inside `<foreignObject>` and inside any element outside the SVG namespace
  (other than the editor namespaces), nothing is deleted: resvg does not render
  that content, so parity could not check it.
- CSS that can select on structure: when a `<style>` element contains, outside
  comments, strings and `url(...)`, a structural pseudo-class (`:empty`,
  `:nth-`, `:first-`, `:last-`, `:only-`, `:root`), a functional pseudo-class
  that can hold one (`:not(`, `:has(`, `:is(`, `:where(`), a sibling combinator
  (`+`, `~`), an attribute selector (`[`) or an `@import` (a style sheet that
  cannot be read), or when the document has an `xml-stylesheet` instruction,
  deletions 4 to 7 are off. Only the prolog, comments and the outer whitespace
  are deleted.

The output is deterministic, and a second pass returns its input unchanged: each
deletion removes everything it matches in one pass, and what is kept by a guard
is kept again. A unit test checks this on every fixture.

## Parity

`compare` parses both documents with the bundled font (so text is drawn the same
way on every platform), and fails when their sizes differ. It renders each at 1×
and 2× the SVG's size on a transparent pixmap, scaled down so that a render is
at most 4096 × 4096 pixels, and compares the premultiplied RGBA pixels exactly.
The report gives the number of differing pixels at the first scale that differs.
An optimized form that does not parse is a parity failure. A file that does not
change is not rendered.

Parity is the safety net for cases the transform cannot see. The fixture
`tests/fixtures/opt-parity-fail.svg` draws a shape defined inside `<metadata>`
through `<use>`: deleting the metadata changes the pixels, and `optimize`
reports `FAIL`, exits `1` and does not write the file.

## Output

One line per file, then a summary line, as in `check`:

```text
PASS  a.svg  1266 -> 577 bytes (-689), pixels identical, not written (use --write)
PASS  b.svg  already optimized (130 bytes)
FAIL  c.svg  365 -> 137 bytes (-228), 100 of 400 pixels differ at 1x, not written
3 files: 2 passed, 1 failed, 1 would change
```

With `--write` the suffix of a passing, changed file is `written` and the
summary ends with `W written`. The state word is coloured as in `check`. A file
that cannot be read, parsed or written is reported on stderr with the code
`read_failed`, `parse_failed` or `write_failed`, and the other files are still
processed. The summary line is left out when no file could be processed.

With `--json` the envelope has `schema` `diagctl/optimize/v1`, one result per
processed file,
`{file, status, changed, written, bytes_before, bytes_after,
detail}`, with
`status` `pass` or `fail`, and the summary
`{files, pass, fail, changed, written}`. `changed` counts the passing files
whose optimized form differs from the file.
