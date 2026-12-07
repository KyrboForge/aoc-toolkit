# Answer submission domain

The offline submission policy prepares an exact account, edition, day, part and
trimmed answer for review. A frontend must obtain deliberate confirmation for
each attempt. The policy checks eligibility again under a per-account lock
before any POST. It rejects locked puzzles, known earned stars, Part 2 while
Part 1 is known to be unsolved (refresh progress if that is stale), previously
rejected guesses, canonical integer guesses outside known bounds, active
cooldowns and concurrent submissions.

The lock never queues another submission. Before a POST, the service saves an
unknown attempt with the answer fingerprint and reserves five minutes. An
interrupted POST, ambiguous delivery or unknown response leaves a hold on
that answer for the same account and puzzle part. If recording the outcome
fails, the reservation is the fallback.
The hold lasts beyond the cooldown and produces an `Unreconciled` error.
A different answer can still pass the normal checks after the cooldown. If the
transport establishes that no POST was sent, the service restores the previous
history and cooldown. Cooldown, authentication-required, locked and
already-solved responses leave no hold. The service never retries.

A caller can use `SubmissionStore::reconcile(account, target, &answer)` after
checking the attempt's status. It releases the hold for that exact account,
puzzle part and answer under the account lock. It returns `false` when there is
no matching hold. The attempt stays in history, with its original outcome and
cooldown. Reconciliation awards no stars and any later attempt still requires
confirmation.

Unknown outcomes wait at least five minutes. Recognized outcomes wait at
least one minute, and a cooldown response with no wait information uses five
minutes. Wait instructions apply regardless of HTTP status or outcome. A wait
instruction that cannot be fully parsed sets a minimum of one hour. The
effective cooldown is the longest of the outcome's minimum, the body wait and
`Retry-After`.

History and cooldowns persist in one versioned JSON file per account under
`dirs::data_local_dir()/kyrboforge/aoc-toolkit/submissions`. This location is
independent of `AOC_TOOLKIT_CACHE_DIR`. The store requires valid schema version 2
state and rejects older state. History includes attempt times, puzzle parts and
outcomes. Rejected guesses and unresolved attempts use HMAC-SHA256 fingerprints
scoped to the edition, day and part. The store generates a random 32-byte key
shared by its accounts. Existing state identifies its key, so a missing, invalid
or replaced key blocks submission. Before an account's first submission, all
existing account state files must be readable, valid and match the shared
key. Answer text and response bodies are never stored.

The key lives beside the state in `fingerprint.key`. A leaked state file alone
leaves the key private. Anyone with the whole directory can test guesses using
the key, and stored numeric bounds can reveal rejected integer guesses. Keep
the directory and its files private. The store rejects symlinks or unexpected
file types at its root and at the entries it uses. On Unix, it creates directories
with mode `0700` and key, state and lock files with mode `0600`. It removes
excess permissions from existing entries and preserves stricter modes.

On Unix, the store syncs the parent directories of newly created directories
and syncs the store directory after publishing the key or state. A sync error
before the POST blocks the attempt. On Windows, the default store relies on
the per-user LocalAppData ACLs. The store syncs file contents there, but directory
entries are not synced, so a power loss can discard a published key or
reservation.

For editions from 2015 through 2024, the final day is Day 25. Starting in 2025,
it is Day 12. The toolkit rejects final-day Part 2 in every edition. The user
claims that star on the website after collecting the other stars. A correct
answer response confirms only the submitted part, including final-day Part 1.
Confirmed stars can be applied over absent or stale calendar snapshots without
changing their sync timestamps. These final-day rules are covered by offline
tests and have not been verified against live server responses.

Live submission is disabled pending [#63] and [#64]. Remaining work includes the
coordinated live transport, CLI commands `aoc submit`, `aoc run --submit` and
`aoc submit history`, progress, TUI and README integration, and the coordinated
Part 2 description refresh after a correct Part 1 response.

[#63]: https://github.com/KyrboForge/aoc-toolkit/issues/63
[#64]: https://github.com/KyrboForge/aoc-toolkit/issues/64
