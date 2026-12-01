# Language support

Rust is the first adapter and is under development (serving as the reference implementation for project initialization, scaffolding, execution, and `aoc bench` benchmarking). The toolkit has not yet declared a stable public support matrix or cross-language runner protocol. Other languages are planned but not implemented.

## Support tiers

| Tier | Requirements |
| --- | --- |
| Stable | Supported commands work, documented runtime and platform requirements, automated integration tests, active maintenance. |
| Experimental | Functional subset with clearly documented limitations; interfaces may change. |
| Community | Community-maintained integration with an explicit maintenance and compatibility scope. |

The initial release target is macOS (ARM64 and x86_64), Linux (ARM64 and x86_64) and Windows (x86_64). A build target is not a support guarantee; support depends on successful tests and documented runtime requirements.

See [adding a language](contributing/adding-a-language.md) for adapter acceptance criteria.
