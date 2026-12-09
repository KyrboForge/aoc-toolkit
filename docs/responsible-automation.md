# Responsible automation

AOC Toolkit is an independent community project. Advent of Code and Eric Wastl have no affiliation with the toolkit and do not endorse it. Read puzzle descriptions in your browser. The toolkit downloads personal inputs on demand and runs solvers locally. A run, watch or benchmark whose input is not cached makes one Advent of Code request first. Later executions reuse the cache. It does not poll Advent of Code in the background.

Follow the [official Advent of Code guidance](https://adventofcode.com/about) and the [community automation FAQ](https://www.reddit.com/r/adventofcode/wiki/faqs/automation/). Keep personal inputs, session cookies, answers, and full puzzle descriptions out of public repositories, logs, demos, and AI prompts. The toolkit uses original synthetic fixtures. For manually selected public examples in your own tests, follow Advent of Code's guidance and read the [privacy safeguards](privacy.md).

## Caching and request limits

- Inputs are shared across projects and isolated by Advent of Code account. A known session binding and cached input allow reuse without an Advent of Code request or network lock. A cache miss is rechecked under the download lock before downloading. Forced refreshes also use the lock and only replace the cache after a successful download. See [cache paths](configuration.md#global-cache).
- Toolkit HTTP requests share a cross-process coordinator under the platform cache directory. It applies across accounts and input-cache overrides for processes sharing that directory. It does not coordinate separate OS users or devices.
- The coordinator reserves at least 60 seconds between request starts and at least 15 minutes between calendar request starts. HTTP 429 and 403 impose at least 15 minutes of shared backoff. A longer valid `Retry-After` takes precedence. Saved cooldowns persist across process restarts.
- Requests blocked by a cooldown are deferred before sending. The HTTP client does not retry automatically. Wait for the reported interval before retrying manually. See [verified stars](progress.md#verified-stars) for calendar snapshot reuse and refresh behavior.

## Request recovery

The coordinator saves an unfinished-request marker before sending and clears it when it saves the outcome and any server backoff. An interruption or failed save can leave the marker in place. It has no automatic expiry because a server-requested wait may be unknown. Subsequent requests from processes sharing the coordinator are blocked.

Fix the cause, check the site in your browser, and observe any server wait. Then run `aoc recover-requests` in an interactive terminal and type `yes`. Recovery is refused until 15 minutes after the unfinished request. It sends no HTTP request and preserves recorded cooldowns. A longer server wait that could not be saved is not restored.

## Contact and reporting

The default HTTP User-Agent is `aoc-toolkit/<version> (https://github.com/KyrboForge/aoc-toolkit/issues)`, for example `aoc-toolkit/0.1.0-beta.1 (https://github.com/KyrboForge/aoc-toolkit/issues)`. A build that sets the build-time `AOC_TOOLKIT_MAINTAINER_CONTACT` variable appends ` contact: <value>`. Published builds do not set it. The project currently has no dedicated monitored maintainer contact. Providing one remains a stable-release requirement.

Report excessive requests through [GitHub Issues](https://github.com/KyrboForge/aoc-toolkit/issues). For vulnerabilities, follow the [security policy](../SECURITY.md). Omit private data from reports. Release audit work is tracked in [responsible automation #63](https://github.com/KyrboForge/aoc-toolkit/issues/63) and [privacy safeguards #64](https://github.com/KyrboForge/aoc-toolkit/issues/64).
