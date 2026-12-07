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
8. A note on AI-assisted development.
9. Support Advent of Code and Acknowledgements.

## AI-assisted development

Place this disclosure before Acknowledgements, separate from the feature sections.

### A note on AI-assisted development

AoC Toolkit grew out of my personal Advent of Code tooling, originally designed and implemented by hand.

AI-assisted development tools are used to help refine the implementation, improve code quality, expand test coverage, review changes and maintain documentation. Architectural decisions, product direction and final responsibility remain with the maintainer.

AoC Toolkit does not use AI to solve Advent of Code puzzles, generate puzzle solutions or process private puzzle inputs.

**The toolkit helps you solve puzzles. It doesn't solve them for you.**

The joy of Advent of Code is in the solving — and we intend to keep it that way.

Describe AI assistance across the toolkit's development and keep the distinction between
maintainer-authored origins and later contributions. Avoid presenting the toolkit as
AI-powered or implying Advent of Code endorsement. Carry the same distinction into
[release materials (#70)](https://github.com/KyrboForge/aoc-toolkit/issues/70).

## Support Advent of Code and Acknowledgements

AoC Toolkit wouldn't exist without Advent of Code and the incredible work of Eric Wastl.

If this toolkit makes your Advent of Code experience a little better, consider supporting the person who makes the adventure possible in the first place.

**We build the tools. Eric makes the magic happen.**

Support goes directly to Eric Wastl and Advent of Code. AoC Toolkit and KyrboForge
receive none of it. [Support Advent of Code](https://adventofcode.com/support) ·
[Official 2026 sponsors](https://adventofcode.com/2026/sponsors) ·
[Advent of Code](https://adventofcode.com)

A special thank you to [@UncleScientist](https://github.com/UncleScientist) and [aoclib-rs](https://github.com/UncleScientist/aoclib-rs). Discovering that project inspired me to start building my own Advent of Code solutions and tooling. AoC Toolkit was later extracted from that personal project into a standalone toolkit for others to use.

Use direct official links. Keep sponsor names, logos, ads, tracking, affiliate links,
toolkit fundraising, implied affiliation and automated outreach out of this section.
Keep puzzle reading in the browser. Coordinate the short TUI wording with
[issue #57](https://github.com/KyrboForge/aoc-toolkit/issues/57).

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
