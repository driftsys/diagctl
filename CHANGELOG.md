# Changelog

## [0.3.3] (2026-12-25)

Maintenance release with no user-facing changes.

[0.3.3]: https://github.com/driftsys/diagctl/compare/v0.3.2...v0.3.3

## [0.3.2] (2026-12-25)

### Features

- **freshness:** check that each SVG matches its source ([#70]) ([0b26284]),
  closes [#16]
- **check:** find labels that are wider than their node ([#69]) ([95c9792]),
  closes [#18]

[0.3.2]: https://github.com/driftsys/diagctl/compare/v0.3.1...v0.3.2
[0b26284]: https://github.com/driftsys/diagctl/commit/0b26284
[#70]: https://github.com/driftsys/diagctl/issues/70
[#16]: https://github.com/driftsys/diagctl/issues/16
[95c9792]: https://github.com/driftsys/diagctl/commit/95c9792
[#69]: https://github.com/driftsys/diagctl/issues/69
[#18]: https://github.com/driftsys/diagctl/issues/18

## [0.3.1] (2026-12-24)

### Bug Fixes

- **check:** use the displayed place of a background ([#67]) ([015e878]), closes
  [#64]
- **check:** do not count thin decorations as nodes ([#66]) ([11058f7]), closes
  [#61]
- **check:** find the boxes of a draw.io export ([#65]) ([0c45016]), closes
  [#58]
- **check:** use the displayed place of a transformed use element ([#63])
  ([7a80bfc]), closes [#56]
- **check:** do not count a PlantUML activation bar as a node ([#60])
  ([8a80fe6]), closes [#54]

[0.3.1]: https://github.com/driftsys/diagctl/compare/v0.3.0...v0.3.1
[015e878]: https://github.com/driftsys/diagctl/commit/015e878
[#67]: https://github.com/driftsys/diagctl/issues/67
[#64]: https://github.com/driftsys/diagctl/issues/64
[11058f7]: https://github.com/driftsys/diagctl/commit/11058f7
[#66]: https://github.com/driftsys/diagctl/issues/66
[#61]: https://github.com/driftsys/diagctl/issues/61
[0c45016]: https://github.com/driftsys/diagctl/commit/0c45016
[#65]: https://github.com/driftsys/diagctl/issues/65
[#58]: https://github.com/driftsys/diagctl/issues/58
[7a80bfc]: https://github.com/driftsys/diagctl/commit/7a80bfc
[#63]: https://github.com/driftsys/diagctl/issues/63
[#56]: https://github.com/driftsys/diagctl/issues/56
[8a80fe6]: https://github.com/driftsys/diagctl/commit/8a80fe6
[#60]: https://github.com/driftsys/diagctl/issues/60
[#54]: https://github.com/driftsys/diagctl/issues/54

## [0.3.0] (2026-12-23)

### Documentation

- **repo:** correct the README and the release recipe ([#59]) ([abf75ab]),
  closes [#47]

### Bug Fixes

- **check:** read the light and dark colours of a draw.io export ([#57])
  ([ab8bb5b]), closes [#49]
- **check:** read the font size that a text really has ([#55]) ([ca5dc09]),
  closes [#51]
- **check:** measure files that have a DOCTYPE ([#52]) ([ad7ee91]), closes [#48]
- **check:** ignore a shape that paints nothing ([#53]) ([1c0a448])

### Features

- **docs:** add an agent skill for diagctl ([#50]) ([65e1a57])

[0.3.0]: https://github.com/driftsys/diagctl/compare/v0.2.0...v0.3.0
[abf75ab]: https://github.com/driftsys/diagctl/commit/abf75ab
[#59]: https://github.com/driftsys/diagctl/issues/59
[#47]: https://github.com/driftsys/diagctl/issues/47
[ab8bb5b]: https://github.com/driftsys/diagctl/commit/ab8bb5b
[#57]: https://github.com/driftsys/diagctl/issues/57
[#49]: https://github.com/driftsys/diagctl/issues/49
[ca5dc09]: https://github.com/driftsys/diagctl/commit/ca5dc09
[#55]: https://github.com/driftsys/diagctl/issues/55
[#51]: https://github.com/driftsys/diagctl/issues/51
[ad7ee91]: https://github.com/driftsys/diagctl/commit/ad7ee91
[#52]: https://github.com/driftsys/diagctl/issues/52
[#48]: https://github.com/driftsys/diagctl/issues/48
[1c0a448]: https://github.com/driftsys/diagctl/commit/1c0a448
[#53]: https://github.com/driftsys/diagctl/issues/53
[65e1a57]: https://github.com/driftsys/diagctl/commit/65e1a57
[#50]: https://github.com/driftsys/diagctl/issues/50

## [0.2.0] (2026-12-22)

### Documentation

- **docs:** correct the CI and release statements ([#43]) ([849a780])
- **docs:** archive the display contract and output decisions ([#42])
  ([669ee61])
- **repo:** fix just build steps and install tag example ([#32]) ([6e0baf7])

### Bug Fixes

- **check:** accept an opaque white root CSS background ([#38]) ([ef7be86])

### Features

- **cli:** add the pair command for source+SVG pairs ([#45]) ([1e59e8c]), closes
  [#17]
- **optimize:** add a conservative optimizer with pixel parity ([#44])
  ([36492f8]), closes [#15]
- **cli:** add colour, a summary line, help examples and --strict ([#41])
  ([6fd58fc])
- **cli:** add a --json envelope to every command ([#40]) ([7af0600])
- **check:** accept one or more files ([#39]) ([c24c6f5])
- **check:** add the opaque-background check for --target markdown ([#37])
  ([6a6cc0a]), closes [#21]
- **check:** check the displayed font size for --target markdown ([#36])
  ([0d747a5]), closes [#20]
- **check:** add the dimensions check for --target markdown ([#35]) ([b383884]),
  closes [#19]
- **check:** add the --target html|markdown option ([#34]) ([df50094]), refs
  [#14]
- **cli:** add display contract and report its version ([#31]) ([a0a6a86]), refs
  [#22]

### Refactoring

- **cli:** remove the ascii stub subcommand ([#33]) ([4aaa52b])

[0.2.0]: https://github.com/driftsys/diagctl/compare/v0.1.0...v0.2.0
[849a780]: https://github.com/driftsys/diagctl/commit/849a780
[#43]: https://github.com/driftsys/diagctl/issues/43
[669ee61]: https://github.com/driftsys/diagctl/commit/669ee61
[#42]: https://github.com/driftsys/diagctl/issues/42
[6e0baf7]: https://github.com/driftsys/diagctl/commit/6e0baf7
[#32]: https://github.com/driftsys/diagctl/issues/32
[ef7be86]: https://github.com/driftsys/diagctl/commit/ef7be86
[#38]: https://github.com/driftsys/diagctl/issues/38
[1e59e8c]: https://github.com/driftsys/diagctl/commit/1e59e8c
[#45]: https://github.com/driftsys/diagctl/issues/45
[#17]: https://github.com/driftsys/diagctl/issues/17
[36492f8]: https://github.com/driftsys/diagctl/commit/36492f8
[#44]: https://github.com/driftsys/diagctl/issues/44
[#15]: https://github.com/driftsys/diagctl/issues/15
[6fd58fc]: https://github.com/driftsys/diagctl/commit/6fd58fc
[#41]: https://github.com/driftsys/diagctl/issues/41
[7af0600]: https://github.com/driftsys/diagctl/commit/7af0600
[#40]: https://github.com/driftsys/diagctl/issues/40
[c24c6f5]: https://github.com/driftsys/diagctl/commit/c24c6f5
[#39]: https://github.com/driftsys/diagctl/issues/39
[6a6cc0a]: https://github.com/driftsys/diagctl/commit/6a6cc0a
[#37]: https://github.com/driftsys/diagctl/issues/37
[#21]: https://github.com/driftsys/diagctl/issues/21
[0d747a5]: https://github.com/driftsys/diagctl/commit/0d747a5
[#36]: https://github.com/driftsys/diagctl/issues/36
[#20]: https://github.com/driftsys/diagctl/issues/20
[b383884]: https://github.com/driftsys/diagctl/commit/b383884
[#35]: https://github.com/driftsys/diagctl/issues/35
[#19]: https://github.com/driftsys/diagctl/issues/19
[df50094]: https://github.com/driftsys/diagctl/commit/df50094
[#34]: https://github.com/driftsys/diagctl/issues/34
[#14]: https://github.com/driftsys/diagctl/issues/14
[a0a6a86]: https://github.com/driftsys/diagctl/commit/a0a6a86
[#31]: https://github.com/driftsys/diagctl/issues/31
[#22]: https://github.com/driftsys/diagctl/issues/22
[4aaa52b]: https://github.com/driftsys/diagctl/commit/4aaa52b
[#33]: https://github.com/driftsys/diagctl/issues/33

## 0.1.0 (2026-11-11)

### Features

- add Layer-1 min-font-size check (font-size below 8px floor) ([a857689])
- add Layer-2 label-overflow check (label bbox past viewBox edge) ([9bb5414])
- embed metrics font + svg::shaped_tree for deterministic text geometry
  ([6046146])
- Layer-0 no-fixed-dimensions check + conform in-band fixture ([a771baf])
- Layer-1 min-stroke-width + font-family checks ([6230236])
- Layer-1 contrast check (WCAG stroke vs background) ([e7724a6])
- color module (WCAG luminance + contrast ratio) ([c841d76])
- Layer-2 edge-node-overlap check ([ea6afd7])
- seg::segment_enters_rect for edge-node overlap ([1346034])
- Layer-2 edge-crossings check on the edge polyline foundation ([bf77064])
- geom::edges extracts flattened absolute edge polylines ([4c2cd22])
- geom::seg bezier flattening + segment intersection ([2f59f4b])
- Layer-2 node-overlap check on the geom foundation ([67f3878])
- geom::model classifies nodes/edges/background from usvg tree ([f26e183])
- BBox geometry primitives for Layer-2 checks ([8628338])
- CLI dispatch, check command, and stubbed subcommands ([8f38d92])
- Layer-0 viewBox-present check ([d9d0dbd])
- Layer-2 aspect-ratio check (threshold 2.5) ([e27f1d0])
- svg::load parses fixtures via usvg ([24b2c31])

### Documentation

- README reflects the 11-check gate incl. min-font-size ([763a691])
- fix stale 9-check count in README run example ([2a4d0e1])
- README reflects the 10-check gate incl. label-overflow ([6cb1f6a])
- README reflects the 9-check gate + remaining debt ([cbccbac])
- README build/test/run + lock Rust stack ([eb382b3])

[a857689]: https://github.com/driftsys/diagctl/commit/a857689
[9bb5414]: https://github.com/driftsys/diagctl/commit/9bb5414
[6046146]: https://github.com/driftsys/diagctl/commit/6046146
[a771baf]: https://github.com/driftsys/diagctl/commit/a771baf
[6230236]: https://github.com/driftsys/diagctl/commit/6230236
[e7724a6]: https://github.com/driftsys/diagctl/commit/e7724a6
[c841d76]: https://github.com/driftsys/diagctl/commit/c841d76
[ea6afd7]: https://github.com/driftsys/diagctl/commit/ea6afd7
[1346034]: https://github.com/driftsys/diagctl/commit/1346034
[bf77064]: https://github.com/driftsys/diagctl/commit/bf77064
[4c2cd22]: https://github.com/driftsys/diagctl/commit/4c2cd22
[2f59f4b]: https://github.com/driftsys/diagctl/commit/2f59f4b
[67f3878]: https://github.com/driftsys/diagctl/commit/67f3878
[f26e183]: https://github.com/driftsys/diagctl/commit/f26e183
[8628338]: https://github.com/driftsys/diagctl/commit/8628338
[8f38d92]: https://github.com/driftsys/diagctl/commit/8f38d92
[d9d0dbd]: https://github.com/driftsys/diagctl/commit/d9d0dbd
[e27f1d0]: https://github.com/driftsys/diagctl/commit/e27f1d0
[24b2c31]: https://github.com/driftsys/diagctl/commit/24b2c31
[763a691]: https://github.com/driftsys/diagctl/commit/763a691
[2a4d0e1]: https://github.com/driftsys/diagctl/commit/2a4d0e1
[6cb1f6a]: https://github.com/driftsys/diagctl/commit/6cb1f6a
[cbccbac]: https://github.com/driftsys/diagctl/commit/cbccbac
[eb382b3]: https://github.com/driftsys/diagctl/commit/eb382b3
