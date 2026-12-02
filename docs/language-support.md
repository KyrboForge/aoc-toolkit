# Language support

Rust is the first adapter and is under development (serving as the reference implementation for project initialization, scaffolding, execution, and `aoc bench` benchmarking). The toolkit has not yet declared a stable public support matrix or cross-language runner protocol. Other languages are planned but not implemented.

## Support tiers

| Tier | Requirements |
| --- | --- |
| Stable | Supported commands work, documented runtime and platform requirements, automated integration tests, active maintenance. |
| Experimental | Functional subset with clearly documented limitations; interfaces may change. |
| Community | Community-maintained integration with an explicit maintenance and compatibility scope. |

The initial release target is macOS (ARM64 and x86_64), Linux (ARM64 and x86_64) and Windows (x86_64). A build target is not a support guarantee; support depends on successful tests and documented runtime requirements.

## Benchmark history

When a language supports `aoc bench`, history is language-scoped: records are stored under `.aoc-toolkit/benchmarks/<language>/runs/` and are only listed and compared within the same language. The adapter extension point is the runtime-version metadata hook in `src/adapters/mod.rs` (`runtime_version`), which returns the toolchain version (Rust reports `rustc --version`) or an explicit `unavailable` marker. Rust is the only implemented adapter; no other language is qualified for benchmarking or history. See [benchmark history](benchmark-history.md).

See [adding a language](contributing/adding-a-language.md) for adapter acceptance criteria.
