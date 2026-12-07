# README information architecture (proposal)

Proposal for [issue #27](https://github.com/KyrboForge/aoc-toolkit/issues/27). `README.md`
is not changed yet.

## Order

1. Hero: logo, tagline "Less setup. More solving. More stars.", badges, short navigation.
2. Hero GIF (`workflow` or `dashboard`, labelled as sample data if the latter).
3. Installation and quickstart (`quickstart` GIF).
4. Feature grid, one line and one link per feature.
5. Short sections, each with at most one image: daily workflow; progress sync and README
   export; benchmarks and history (`benchmark`); watch mode; configuration and themes
   (`themes`); platforms and languages.
6. Links: documentation, architecture, contributing, roadmap, license, support.
7. Responsible automation.
8. Acknowledgements.

## What moves out

The README keeps what a first-time user needs. Detail belongs in `docs/`:

| Current README section | Destination |
| --- | --- |
| Terminal UI | `docs/tui.md` |
| Benchmarking | `docs/benchmarking.md`, `docs/benchmark-history.md` |
| Progress tracking | `docs/progress.md` |
| Cargo features | `docs/architecture.md` |

## Assets

```text
demos/                 sources: tapes, fixtures, scripts
docs/assets/logo.svg
docs/assets/banner.svg
docs/assets/screenshots/<tape or view>.png
docs/assets/demos/<tape>.gif
```

Media is generated as described in [`demos/README.md`](../demos/README.md). Neither
`demos/` nor `docs/assets/` is part of the published crate, so the README must reference
images by absolute repository URL for them to render on crates.io.
