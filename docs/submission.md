# Answer submission domain

The offline submission policy prepares an exact account, edition, day, part and
trimmed answer for review. A frontend must obtain deliberate confirmation for
each attempt. The policy checks eligibility again under a per-account lock
before any POST. It rejects locked puzzles, known earned stars, Part 2 while
Part 1 is known to be unsolved (refresh progress if that is stale), previously
rejected guesses, canonical integer guesses outside known bounds, active
cooldowns and concurrent submissions. The last day's Part 2 is excluded
because the final star does not require an answer submission.

The lock never queues another submission. Before a POST, the service records
an unknown attempt and reserves five minutes. Ambiguous delivery keeps that
cooldown. An unknown response waits at least five minutes, or longer if
`Retry-After` requires it. A recognized response waits at least one minute, or
longer if the server wait or `Retry-After` requires it. A cooldown
response without a known wait uses five minutes. If the transport establishes
that no POST was sent, the service restores the previous history and cooldown.
The service never retries.

History and cooldowns persist in one versioned JSON file per account under
`dirs::data_local_dir()/kyrboforge/aoc-toolkit/submissions`. This location is
independent of `AOC_TOOLKIT_CACHE_DIR`. Invalid or unsupported state blocks
submission. History includes attempt times, puzzle parts and outcomes. Only
rejected guesses contribute SHA-256 fingerprints or derived numeric bounds.
Unsalted fingerprints allow offline guessing of low-entropy rejects, and numeric
bounds can reveal the rejected guess. Treat these files as private. Correct
answer text and response bodies are never stored.

Only a correct response confirms a star, for that exact part. Those
confirmations can be applied over absent or stale calendar snapshots without
changing their sync timestamps.

Live submission is disabled pending [#63] and [#64]. Remaining work includes the
coordinated live transport, CLI commands `aoc submit`, `aoc run --submit` and
`aoc submit history`, progress, TUI and README integration, and the coordinated
Part 2 description refresh after a correct Part 1 response.

[#63]: https://github.com/KyrboForge/aoc-toolkit/issues/63
[#64]: https://github.com/KyrboForge/aoc-toolkit/issues/64
