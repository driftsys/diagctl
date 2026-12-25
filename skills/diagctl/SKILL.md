---
name: diagctl
description: Use when adding, rendering, editing or reviewing an SVG diagram in a repository, including one exported from PlantUML, D2 or draw.io or shown in a README or other Markdown page, and when diagram text is too small, a diagram is unreadable in dark mode, or CI reports a diagctl failure.
---

# diagctl

A diagram can look right in a preview and still be unreadable where it is shown:
the page shrinks a wide SVG and its text, and dark mode hides dark lines that
have no background. `diagctl` finds these faults in the SVG file.

**A diagram is finished when `check` and `pair` exit 0 on the final, staged
files, or when you reported each `FAIL` that is left to the user.** This
includes faults that were there before your change.

## Steps

1. Edit the source (`.puml`, `.d2` or `.drawio`) and render the SVG next to it,
   with the same base name.
2. Run these commands on the source and the SVG:

   ```sh
   diagctl optimize --write docs/flow.svg
   diagctl check --target markdown docs/flow.svg
   git add docs/flow.puml docs/flow.svg
   diagctl pair docs/flow.svg
   ```

3. For each `FAIL`, fix the source, render again and repeat step 2.
4. Look at the rendered image. Report the last result of each command.

Keep this order, so that `check` reads the file that you commit. `pair` fails
for a source that git does not track.

A `PASS` can also mean that there was nothing to measure: the text then says
`no ...` or counts 0 of something that the image shows. Check that point in the
image yourself.

## Choose the target

| The SVG is shown by                                  | Command                           |
| ---------------------------------------------------- | --------------------------------- |
| a Markdown image or `<img>` (GitHub, GitLab, mdBook) | `diagctl check --target markdown` |
| `<svg>` markup placed directly in an HTML page       | `diagctl check --target html`     |

`html` is the default, and it passes diagrams that are unreadable in Markdown.
Always name the target.

## Fix a failure

| Check                 | Fix in the source                                                                                                                      |
| --------------------- | -------------------------------------------------------------------------------------------------------------------------------------- |
| `viewbox-present`     | Export again with the renderer's defaults.                                                                                             |
| `no-fixed-dimensions` | PlantUML: `skinparam svgDimensionStyle false`. D2: render without `--scale`.                                                           |
| `dimensions`          | No size: remove `skinparam svgDimensionStyle false`, or render D2 with `--scale 1`. Wider than 800 px: see "Too wide" below.           |
| `min-font-size`       | Image wider than 800 px: see "Too wide" below. Otherwise: use a larger font, and do not render at a scale below 1. draw.io: see below. |
| `opaque-background`   | PlantUML: `skinparam backgroundColor white`. D2: `--theme 0`, and no transparent root fill. draw.io: see below.                        |
| `aspect-ratio`        | Change the direction of the layout, or split the diagram.                                                                              |
| `contrast`            | Use a line colour that differs more from the background. draw.io: see below.                                                           |
| `min-stroke-width`    | Use a thicker line.                                                                                                                    |
| `font-family`         | Add a generic fallback, such as `Arial, sans-serif`.                                                                                   |
| `node-overlap`        | See "Layout checks" below.                                                                                                             |
| `edge-crossings`      | See "Layout checks" below.                                                                                                             |
| `edge-node-overlap`   | See "Layout checks" below.                                                                                                             |
| `label-overflow`      | Shorten the label or break it into lines, make its box wider, or add space around the drawing.                                         |
| `pair-naming`         | No source: see "No source" below. Several sources: keep the one that the SVG comes from, and ask the user about the others.            |
| `source-committed`    | Stage the source. If git ignores it, ask the user.                                                                                     |

- **Too wide:** lay the diagram out from top to bottom, or split it. Rendering
  at a smaller scale does not help, because the text shrinks too.
- **Layout checks:** look at the image. If shapes or lines really collide,
  change the order or the direction of the layout. If they do not, the result is
  false: report it to the user and do not distort the diagram. Boxes without a
  label that are at most 10 px wide or high are not compared.
- **draw.io:** put a rectangle behind the whole drawing with
  `fillColor=#ffffff;strokeColor=none`, and export with the light theme:
  `drawio -x -f svg --svg-theme light`. In the default export, the rectangle
  becomes dark in dark mode, and `opaque-background` fails. Turn off HTML and
  word wrap on the labels (`html=0`), and use a font of 12 px or more. The
  layout checks, except `label-overflow` for the title of a container, do not
  see a shape that holds other shapes, a shape without a fill, an image, or a
  box in the sketch style: look at the image too. They compare bounding boxes,
  so a diamond, an ellipse or a rotated shape can fail without a collision.
- **No source:** search the repository and its history. If there is none, draw
  the diagram again in D2 or PlantUML, and tell the user that it was redrawn.

## Check an existing diagram against its source

`diagctl freshness docs/flow.svg` renders the source again and fails when the
SVG no longer matches it. It needs the renderer, and it changes no file. Use it
for an SVG that you did not just render.

- Pass the options that the SVG was rendered with, for example
  `--drawio-args "--svg-theme light"`. Without them, the SVG is reported as
  stale.
- `FAIL` prints the command that writes the SVG again. Before you run it, check
  that the options are right, and afterwards look at the image.
- Another renderer version or another operating system can also give `FAIL`. If
  the source did not change, tell the user instead of rendering again.
- Do not run it on a source that you do not trust: the renderer can read local
  files.

`diagctl check --help` lists every option. Exit code 1 means that a check
failed, and 2 that a file could not be checked.

If `diagctl` is not installed, ask the user before you install it
(<https://github.com/driftsys/diagctl#install>). Without it, say that the
diagram was not checked.
