---
name: diagctl
description: Use when adding, rendering, editing or reviewing an SVG diagram in a repository, including one exported from PlantUML, D2 or draw.io or shown in a README or other Markdown page, and when diagram text is too small, a diagram is unreadable in dark mode, or CI reports a diagctl failure.
---

# diagctl

A diagram can look right in a preview and still be unreadable where it is shown:
the page shrinks a wide SVG and its text, and dark mode hides dark lines that
have no background. `diagctl` measures the SVG as the reader sees it.

**A diagram is finished when `check` and `pair` exit 0 on the final files.** A
problem that you noticed but did not fix is not finished, even if it was there
before your change.

## Steps

1. Edit the source (`.puml`, `.d2` or `.drawio`) and render the SVG next to it,
   with the same base name.
2. Stage both files. `pair` fails for a source that git does not track.
3. Run:

   ```sh
   diagctl optimize --write docs/flow.svg
   diagctl check --target markdown docs/flow.svg
   diagctl pair docs/flow.svg
   ```

4. Fix each `FAIL` in the source, render again and repeat step 3.
5. Report the last result of each command.

Run `optimize` first: `check` gives wrong results for a file with a DOCTYPE,
which draw.io writes, and `optimize` removes it.

## Choose the target

| The SVG is shown by                                  | Use                 |
| ---------------------------------------------------- | ------------------- |
| a Markdown image or `<img>` (GitHub, GitLab, mdBook) | `--target markdown` |
| `<svg>` markup placed directly in an HTML page       | `--target html`     |

`html` is the default, and it passes diagrams that are unreadable in Markdown.
Always name the target.

## Fix a failure

| `FAIL`                            | Fix in the source                                                                                                                                                        |
| --------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `dimensions`, no width and height | PlantUML: remove `skinparam svgDimensionStyle false`. D2: render with `--scale 1`.                                                                                       |
| `dimensions`, wider than 800 px   | Lay the diagram out from top to bottom, or split it. A smaller scale makes the text smaller.                                                                             |
| `min-font-size`                   | Make the diagram narrower first. A larger font often makes it wider.                                                                                                     |
| `opaque-background`               | PlantUML: `skinparam backgroundColor white`. draw.io: no export setting passes yet (<https://github.com/driftsys/diagctl/issues/49>), so report this `FAIL` to the user. |
| `aspect-ratio`                    | Change the direction of the layout, or split the diagram.                                                                                                                |
| `pair-naming`, no source          | Look for the source first and ask the user if it is not in the repository. If there is none, draw the diagram again in D2 or PlantUML and say so.                        |

`diagctl check --help` lists every option. Exit code 1 means that a check
failed, and 2 that a file could not be checked.

If `diagctl` is not installed, ask the user before you install it
(<https://github.com/driftsys/diagctl#install>). Without it, say that the
diagram was not checked.
