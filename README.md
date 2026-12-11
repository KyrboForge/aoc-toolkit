<h1 align="center">
  <img src="https://raw.githubusercontent.com/KyrboForge/aoc-toolkit/main/docs/assets/banner.svg" alt="AoC Toolkit, a KyrboForge project" width="960">
</h1>

<p align="center"><strong>Less setup. More solving. More stars.</strong></p>
<p align="center">AoC Toolkit gives you a CLI and an interactive terminal dashboard to scaffold, run, benchmark, and track your own Advent of Code solutions.</p>

<p align="center">
  <a href="https://crates.io/crates/aoc-toolkit"><img src="https://img.shields.io/crates/v/aoc-toolkit" alt="Latest version on crates.io"></a>
  <a href="https://github.com/KyrboForge/aoc-toolkit/actions/workflows/ci.yml"><img src="https://github.com/KyrboForge/aoc-toolkit/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI status on main"></a>
  <a href="https://github.com/KyrboForge/aoc-toolkit/blob/main/Cargo.toml"><img src="https://img.shields.io/badge/Rust%20edition-2024-orange" alt="Rust edition 2024"></a>
  <a href="https://github.com/KyrboForge/aoc-toolkit/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
  <a href="https://ratatui.rs/"><img src="https://img.shields.io/badge/TUI-Ratatui-6A55A3" alt="TUI built with Ratatui"></a>
</p>

<p align="center">
  <a href="https://sonarcloud.io/dashboard?id=KyrboForge_aoc-toolkit"><img src="https://sonarcloud.io/api/project_badges/measure?project=KyrboForge_aoc-toolkit&amp;metric=alert_status" alt="Quality Gate"></a>
  <a href="https://sonarcloud.io/dashboard?id=KyrboForge_aoc-toolkit"><img src="https://sonarcloud.io/api/project_badges/measure?project=KyrboForge_aoc-toolkit&amp;metric=coverage" alt="Coverage"></a>
  <a href="https://sonarcloud.io/dashboard?id=KyrboForge_aoc-toolkit"><img src="https://sonarcloud.io/api/project_badges/measure?project=KyrboForge_aoc-toolkit&amp;metric=sqale_rating" alt="Maintainability"></a>
  <a href="https://sonarcloud.io/dashboard?id=KyrboForge_aoc-toolkit"><img src="https://sonarcloud.io/api/project_badges/measure?project=KyrboForge_aoc-toolkit&amp;metric=reliability_rating" alt="Reliability"></a>
  <a href="https://sonarcloud.io/dashboard?id=KyrboForge_aoc-toolkit"><img src="https://sonarcloud.io/api/project_badges/measure?project=KyrboForge_aoc-toolkit&amp;metric=security_rating" alt="Security"></a>
  <a href="https://sonarcloud.io/dashboard?id=KyrboForge_aoc-toolkit"><img src="https://sonarcloud.io/api/project_badges/measure?project=KyrboForge_aoc-toolkit&amp;metric=duplicated_lines_density" alt="Duplicated Lines"></a>
</p>

<p align="center">
  <a href="#install-and-quickstart">Quickstart</a> · <a href="#features">Features</a> ·
  <a href="#daily-workflow">Workflow</a> · <a href="#documentation-and-support">Docs and support</a>
</p>

<p align="center">
  <img src="docs/assets/demos/hero.gif" alt="Animated terminal dashboard: the season calendar is browsed, day 1 is opened and run, and both answers appear with their timings in the puzzle workspace" width="900">
  <br><em>Recorded from the real TUI on <code>main</code> (newer than 0.1.0-beta.1) with synthetic data and no network. <a href="docs/assets/screenshots/hero.png">Static screenshot</a>.</em>
</p>

## Install and quickstart

Choose one installation method. See [GitHub Releases](https://github.com/KyrboForge/aoc-toolkit/releases) for stable releases and release candidates.

### Homebrew (macOS)

```sh
brew install KyrboForge/tap/aoc-toolkit
```

### Shell installer (macOS and Linux)

```sh
curl -fsSL https://raw.githubusercontent.com/KyrboForge/aoc-toolkit/main/install.sh | sh
```

Downloads a prebuilt binary, verifies its SHA-256 checksum and installs it into `~/.local/bin` without sudo. The default selects the latest stable release. Until a stable release is available, pass `--prerelease` (requires `jq`):

```sh
curl -fsSL https://raw.githubusercontent.com/KyrboForge/aoc-toolkit/main/install.sh | sh -s -- --prerelease
```

Prefer to inspect a script before running it? [Read install.sh](https://github.com/KyrboForge/aoc-toolkit/blob/main/install.sh) or download it and run it locally.

### Cargo (all supported platforms)

```sh
cargo install aoc-toolkit --locked
```

For a prerelease, add `--version <version>` using a version listed on [crates.io](https://crates.io/crates/aoc-toolkit). Cargo's default selects a stable version.

### Manual download (including Windows)

Choose your platform's archive and checksum from [GitHub Releases](https://github.com/KyrboForge/aoc-toolkit/releases). Running Rust solutions requires Rust and Cargo with any installation method. [Install and upgrade guide](https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/installation.md)

### Quickstart

Try `aoc tui --demo` to explore sample data offline. To start a Rust solution project, scaffold an unlocked puzzle.

```sh
aoc init winter-puzzles
cd winter-puzzles
aoc new --year 2025 --day 1
```

Write your solver in the generated `src/2025/day1.rs`. Run `aoc setup --manual` for guided sign-in, then `aoc run` to run your solver with your puzzle input. Run `aoc` in the project to open the dashboard. [Rust project guide](https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/rust-projects.md) · [Authentication](https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/authentication.md)

## Features

<table>
  <tr>
    <td width="50%"><strong>🎄 Interactive dashboard</strong><br>Browse the season calendar, pick a puzzle, and inspect results. <a href="https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/tui.md">Terminal UI</a></td>
    <td width="50%"><strong>⚡ Fast execution &amp; benchmarking</strong><br>Run a single part and measure solver time. <a href="https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/benchmarking.md">Benchmarks</a></td>
  </tr>
  <tr>
    <td><strong>⭐ Verified progress tracking</strong><br>Sync earned stars and export a progress table. <a href="https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/progress.md">Progress</a></td>
    <td><strong>🧩 Project scaffolding</strong><br>Generate a Rust project and register new solver stubs. <a href="https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/rust-projects.md">Rust projects</a></td>
  </tr>
  <tr>
    <td><strong>🔐 Secure authentication</strong><br>Store your session in the system credential store. <a href="https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/authentication.md">Authentication</a></td>
    <td><strong>💻 Cross-platform</strong><br>Use the toolkit on macOS, Linux, or Windows. <a href="https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/installation.md">Platforms</a></td>
  </tr>
</table>

## Daily workflow

<a name="terminal-ui"></a>

Use the dashboard to pick a day, open its puzzle in the browser, and see input and solver status. Run or test your solution from the TUI, or use `aoc run` and `aoc test` in the shell. Press `?` in the TUI for shortcuts. [CLI reference](https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/cli.md) · [Terminal UI](https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/tui.md)

### Progress and README export

Local runs record execution outcomes. Use `aoc progress --sync` to refresh verified stars from Advent of Code and `aoc progress --readme --dry-run` to preview a progress table for your solution project's README. [Progress and export](https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/progress.md)

### Benchmarks

`aoc bench` measures solver time across repeated runs. Use `aoc bench history` and `aoc bench compare` to inspect and compare saved measurements. [Benchmarking](https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/benchmarking.md) · [Benchmark history](https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/benchmark-history.md)

<p><img src="docs/assets/demos/benchmark.gif" alt="Animated benchmark workspace: a benchmark runs, then saved history and a comparison show part 1 faster and part 2 slower" width="900"><br><em>Benchmark run, then history and comparison of fixed synthetic records. Recorded from <code>main</code> (newer than 0.1.0-beta.1); durations are not measurements of your machine.</em></p>

### Watch mode

`aoc watch` reruns a solver on project changes. Add `--test` to rerun its tests, or press `W` in the TUI to watch the selected target. Press `l` to follow stdout and stderr in the live console. [Watch mode](https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/watch.md) · [Live console](https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/tui.md#live-console)

<p><img src="docs/assets/demos/workflow.gif" alt="Animated puzzle workspace: a run panics, watch mode reruns after a saved fix and shows the answer, then the submit key points to the browser" width="900"><br><em>A synthetic solver panics, watch mode reruns it after a saved fix, and submitting is left to your browser. Recorded from <code>main</code> (newer than 0.1.0-beta.1).</em></p>

### Configuration and themes

`aoc.toml` holds project settings. Open TUI Settings with `,` to choose a theme, change icons, or adjust motion and mouse support. [Configuration](https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/configuration.md) · [TUI settings](https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/tui.md#settings)

### Platforms and languages

Rust is the only implemented solver adapter. The toolkit targets macOS and Linux on ARM64 and x86_64, and Windows on x86_64. The installation guide covers binary availability and credential-store requirements. [Installation](https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/installation.md) · [Language support](https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/language-support.md)

## Documentation and support

- [Documentation index](https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/README.md) · [Architecture](https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/architecture.md)
- [Contributing](https://github.com/KyrboForge/aoc-toolkit/blob/main/CONTRIBUTING.md) · [Roadmap (#14)](https://github.com/KyrboForge/aoc-toolkit/issues/14) · [MIT license](https://github.com/KyrboForge/aoc-toolkit/blob/main/LICENSE)
- [Troubleshooting](https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/troubleshooting.md) · [Project issues](https://github.com/KyrboForge/aoc-toolkit/issues) · [Security policy](https://github.com/KyrboForge/aoc-toolkit/blob/main/SECURITY.md)

## Responsible automation and privacy

AoC Toolkit is independent of Advent of Code and has no affiliation with or endorsement from Advent of Code or Eric Wastl. Read puzzle text in your browser. From 0.1.0-rc.2, release builds can submit one answer after you confirm it with a code in an interactive terminal; releases up to 0.1.0-rc.1 send you to the browser instead. Nothing submits on its own, and submission history and reconciliation run locally. [Submission details](https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/submission.md)

The toolkit caches inputs per account and reuses them without requests. A single-day run, watch or benchmark with no cached input may download it once, unless a request limit defers it. On `main`, multi-day run and benchmark selections use cached inputs only, and `aoc fetch --all` downloads at most one missing day per invocation and reports the rest as not attempted; `0.1.0-beta.1` still fetches sequentially. Stars sync on request, and request spacing and saved cooldowns apply. There is no background polling. Keep session credentials, private inputs, and answers out of public repositories, logs, demos, and AI prompts. Local privacy audits and optional Git hooks help catch common leaks. UTF-16 BOM scanning and the four-digit submission confirmation are on `main` and require a later release. [Privacy safeguards](https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/privacy.md)

<a name="request-recovery"></a>

If an interrupted request leaves the toolkit blocked, run `aoc recover-requests` in a terminal; it requires a 15-minute wait. The User-Agent is `aoc-toolkit/<version>` with the repository URL and the maintainer contact, [GitHub Issues](https://github.com/KyrboForge/aoc-toolkit/issues), which the maintainer monitors. Report excessive requests there. [Request recovery and responsible automation](https://github.com/KyrboForge/aoc-toolkit/blob/main/docs/responsible-automation.md) · [Official Advent of Code guidance](https://adventofcode.com/about) · [Community automation guidelines](https://www.reddit.com/r/adventofcode/wiki/faqs/automation/)

### A note on AI-assisted development

AoC Toolkit grew out of my personal Advent of Code tooling, originally designed and implemented by hand.

AI-assisted development tools are used to help refine the implementation, improve code quality, expand test coverage, review changes and maintain documentation. Architectural decisions, product direction and final responsibility remain with the maintainer.

AoC Toolkit does not use AI to solve Advent of Code puzzles, generate puzzle solutions or process private puzzle inputs.

**The toolkit helps you solve puzzles. It doesn't solve them for you.**

The joy of Advent of Code is in the solving — and we intend to keep it that way.

## Support Advent of Code and Acknowledgements

> AoC Toolkit wouldn't exist without Advent of Code and the incredible work of Eric Wastl.
>
> If this toolkit makes your Advent of Code experience a little better, consider supporting the person who makes the adventure possible in the first place.
>
> **We build the tools. Eric makes the magic happen.**

Support goes directly to Eric Wastl and Advent of Code. AoC Toolkit and KyrboForge receive none of it.

[Support Advent of Code](https://adventofcode.com/support) · [Official 2026 sponsors](https://adventofcode.com/2026/sponsors) · [Advent of Code](https://adventofcode.com)

A special thank you to [@UncleScientist](https://github.com/UncleScientist) and [aoclib-rs](https://github.com/UncleScientist/aoclib-rs). Discovering that project inspired me to start building my own Advent of Code solutions and tooling. AoC Toolkit was later extracted from that personal project into a standalone toolkit for others to use.
