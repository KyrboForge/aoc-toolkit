# Responsible automation

AOC Toolkit is an independent community project. Advent of Code and Eric Wastl have no affiliation with the toolkit and do not endorse it. Read puzzle descriptions in your browser. The toolkit downloads personal inputs on demand and runs solvers locally. A run, watch or benchmark whose input is not cached makes one Advent of Code request first. Later executions reuse the cache. It does not poll Advent of Code in the background.

Follow the [official Advent of Code guidance](https://adventofcode.com/about) and the [community automation FAQ](https://www.reddit.com/r/adventofcode/wiki/faqs/automation/). Keep personal inputs, session cookies, answers, and full puzzle descriptions out of public repositories, logs, demos, and AI prompts. The toolkit uses original synthetic fixtures. For manually selected public examples in your own tests, follow Advent of Code's guidance and read the [privacy safeguards](privacy.md).

Release builds can also [submit an answer](submission.md): one POST after you confirm it with a four-digit code in an interactive terminal. Nothing submits on its own, retries, queues or skips a cooldown. Debug builds cannot submit.

## Caching and request limits

- Inputs are shared across projects and isolated by Advent of Code account. A known session binding and cached input allow reuse without an Advent of Code request or network lock. A cache miss is rechecked under the download lock before downloading. Forced refreshes also use the lock and only replace the cache after a successful download. See [cache paths](configuration.md#global-cache).
- A definitive HTTP 404 with Advent of Code's input unlock message records unavailability for that account, year and day. The entry expires after five minutes, or at the puzzle's unlock time if that comes sooner. A cached miss reports when to retry and sends no request. Authentication failures, generic 404s, redirects, rate limits, server errors and transport failures leave no negative entry. Use `aoc fetch --year YEAR --day DAY --force` for a corrective refresh. The shared request limits still apply.
- `aoc fetch --all` checks unlocked days in one edition for a locally verified account and lists any missing inputs. Type `yes` in an interactive terminal to download the first missing day, with a limit of one download per invocation. Cached inputs are reused. The command exits after that attempt, including if it fails or is deferred. Run `aoc auth status --verify` first if the session has no local account binding.
- Multi-day run and benchmark selections use cached inputs only. Use `aoc fetch` to prepare missing inputs first.
- Toolkit HTTP requests share a cross-process coordinator under the platform cache directory. It applies across accounts and input-cache overrides for processes sharing that directory. It does not coordinate separate OS users or devices.
- The coordinator reserves at least 180 seconds (3 minutes) between request starts and at least 15 minutes between calendar request starts. HTTP 429 and 403 impose at least 15 minutes of shared backoff. A longer valid `Retry-After` takes precedence. Saved cooldowns persist across process restarts. State saved by earlier versions remains valid and is never shortened; it holds only the earlier 60-second reservation, so one request made within 60 seconds before an upgrade can be followed by another sooner than 180 seconds after it, and later requests use the full interval.
- Requests blocked by a cooldown are deferred before sending. The HTTP client does not retry automatically. Wait for the reported interval before retrying manually. See [verified stars](progress.md#verified-stars) for calendar snapshot reuse and refresh behavior.

## Request recovery

The coordinator saves an unfinished-request marker before sending and clears it when it saves the outcome and any server backoff. An interruption or failed save can leave the marker in place. It has no automatic expiry because a server-requested wait may be unknown. Subsequent requests from processes sharing the coordinator are blocked.

Fix the cause, check the site in your browser, and observe any server wait. Then run `aoc recover-requests` in an interactive terminal and type `yes`. Recovery is refused until 15 minutes after the unfinished request. It sends no HTTP request and preserves recorded cooldowns. A longer server wait that could not be saved is not restored.

## Contact and reporting

Every request the toolkit sends carries the User-Agent `aoc-toolkit/<version> (https://github.com/KyrboForge/aoc-toolkit) contact: https://github.com/KyrboForge/aoc-toolkit/issues`, for example `aoc-toolkit/0.1.0 (https://github.com/KyrboForge/aoc-toolkit) contact: https://github.com/KyrboForge/aoc-toolkit/issues`. This covers input and calendar requests, authentication checks and answer submission. The contact is an HTTPS URL or an email address. Prebuilt releases and `cargo install` builds use the reviewed source contact. A valid build-time `AOC_TOOLKIT_MAINTAINER_CONTACT` overrides it, so a future release can move to a dedicated KyrboForge email address without changing the format. Opening the puzzle page in your browser uses the browser's own User-Agent, and the browser extension sends no Advent of Code request.

**Maintainer decision (#107):** for 0.1.0 the maintainer designated [GitHub Issues](https://github.com/KyrboForge/aoc-toolkit/issues) as the public, monitored contact channel. This is the maintainer's decision. Advent of Code has not formally approved this contact method. No custom domain or email address is required. Validation checks the contact's syntax only; the maintainer monitors the channel, and its public reachability must be rechecked before each release.

A valid server `Retry-After` is honored in full, however long it is, and is never shortened locally. A missing or malformed value falls back to the 15-minute minimum.

Report excessive requests through [GitHub Issues](https://github.com/KyrboForge/aoc-toolkit/issues). For vulnerabilities, follow the [security policy](../SECURITY.md). Omit private data from reports. Release audit work is tracked in [responsible automation #63](https://github.com/KyrboForge/aoc-toolkit/issues/63) and [privacy safeguards #64](https://github.com/KyrboForge/aoc-toolkit/issues/64).
