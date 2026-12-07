# Answer submission

Live submission is disabled in this build pending the maintainer verification
required by [#61] and [#64]. Use the puzzle page in your browser to submit answers. The CLI gives you
the puzzle URL before it runs a solver or prompts for an answer. Local history
and reconciliation remain available.

| Command | Purpose |
| --- | --- |
| `aoc submit --year Y --day D --part P` | Select one answer from a successful structured runner report. |
| `aoc submit --year Y --day D --part P --prompt` | Enter an answer with terminal echo disabled during entry. |
| `aoc submit --year Y --day D --part P --answer ANSWER` | Supply one answer as an argument. Shell history or process listings can expose it. |
| `aoc run --year Y --day D --part P --submit` | Run one part and select its answer. Omit the year to use the current edition. |
| `aoc submit history --year Y` | Read Unix timestamps, puzzle parts, outcomes, and the remaining account cooldown. |
| `aoc submit reconcile --year Y --day D --part P` | Enter the exact answer with terminal echo disabled to release its uncertainty hold after checking the puzzle in your browser. |

Submission and reconciliation require interactive stdin and stdout. The
confirmation displays the account ID, edition, day, part and exact answer.
Only typing `yes` confirms it. Terminal scrollback can retain the displayed
answer. A submission requires one day and one part and has no force option.
The current session must have a locally verified account binding. Run
`aoc auth status --verify` to establish a missing binding. History and
reconciliation make no Advent of Code requests.

## Local policy and history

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
already-solved responses leave no hold. A redirect is treated as an
unrecognized response, because it does not show whether the answer was
evaluated. The service never retries.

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
A correct response adds the submitted star to CLI progress, the TUI and the
README export for the bound account. Progress reuses saved calendar data and
keeps its original sync timestamp. Missing calendar coverage stays unknown
for other parts. A correct submission uses the opt-in README update configured
for star syncs. A local solver run, reconciliation or any other submission
outcome awards no stars.

The transport uses the same request coordinator as input and calendar
requests, including shared backoff on HTTP 429 and 403. It sends at most one
POST per confirmation, follows no redirects, and reads a bounded response.
Submission resolves the bound session after the solver exits. The toolkit
removes the session environment variable from solver subprocesses and does
not export values it reads from `.env`. A solver runs with your filesystem
permissions and can open project files itself.

Response classification, final-day behavior and HTTP handling have been
checked with synthetic tests only, not against live server responses. Live
POST remains disabled, with no runtime override.

[#61]: https://github.com/KyrboForge/aoc-toolkit/issues/61
[#64]: https://github.com/KyrboForge/aoc-toolkit/issues/64
