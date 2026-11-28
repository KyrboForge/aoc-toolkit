# Architecture

The project is a single Cargo package, `aoc-toolkit`, with library `aoc_toolkit` and global executable `aoc`. Internal Rust modules and additive Cargo features separate responsibilities. The core-only build must not require external dependencies.

- `core`: Rust solver contracts, registry and execution primitives; always available.
- `client`: optional HTTP, input cache and future authentication.
- `runner`: local Rust solver execution; selected by solution projects.
- `application`: use cases independent of presentation.
- `project`: configuration and project discovery.
- `adapters`: language-specific execution and scaffolding.
- `scaffold`: template rendering, filesystem planning and safe application.
- `cli`: argument parsing and terminal presentation.
- Future TUI: a Ratatui frontend using the same application use cases.

The global CLI discovers a project through aoc.toml and invokes its configured language adapter. The Rust adapter invokes Cargo; the local runner is compiled with the user's solutions. No dynamic Rust plugin ABI is required.

## Architectural constraints

- Keep dependencies optional and gated by the features that need them.
- No direct dependencies on consumer solution repositories.
- Keep shared application and project logic language-independent. Prefer concrete adapters until a second language establishes real abstraction needs.
- Do not use shell string interpolation to invoke project runners; pass arguments as separate values.
- Treat project configuration and templates as potentially untrusted inputs; prevent accidental overwrites and directory traversal.
- Keep puzzle input private, cache it, and avoid unnecessary network requests. Future network clients must identify themselves and respect service limits.
- Do not assume macOS for authentication or filesystem paths. Credentials belong in OS-backed secure storage where available (macOS Keychain, Windows Credential Manager, Linux Secret Service or equivalent). Desktop macOS, Windows and Linux are the authentication support targets. Headless servers are not a supported target; an explicit environment-variable override may be retained for development and CI. Do not silently fall back to plaintext. Never log the session cookie.
- Generated AGENTS.md and CLAUDE.md apply to consumer projects, not the toolkit repository.

The process protocol, authentication backend and TUI are not yet finalized. This document states design boundaries, not claims that planned features already exist.
