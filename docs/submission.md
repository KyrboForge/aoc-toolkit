# Answer submission

Release builds from `main`, planned as 0.1.0-rc.2, submit one answer after you
confirm it in an interactive terminal. Releases up to 0.1.0-rc.1 and debug
builds cannot submit: they give you the puzzle URL before running a solver or
prompting for an answer. History and reconciliation work in every build. See
[which builds can submit](#which-builds-can-submit).

| Command | Purpose |
| --- | --- |
| `aoc submit --year Y --day D --part P` | Select one answer from a successful structured runner report. |
| `aoc submit --year Y --day D --part P --prompt` | Enter an answer with terminal echo disabled during entry. |
| `aoc submit --year Y --day D --part P --answer ANSWER` | Supply one answer as an argument. Shell history or process listings can expose it. |
| `aoc run --year Y --day D --part P --submit` | Run one part and select its answer. Omit the year to use the current edition. |
| `aoc submit history --year Y` | Read Unix timestamps, puzzle parts, outcomes, and the remaining account cooldown. |
| `aoc submit reconcile --year Y --day D --part P` | Enter the exact answer with terminal echo disabled to release its uncertainty hold after checking the puzzle in your browser. |

Submission and reconciliation require interactive stdin and stdout. The
four-digit confirmation described here is on main and is absent from
0.1.0-beta.1. The CLI and TUI show the account ID, edition, day, part, exact answer and a fresh
four-digit code for each review. Enter the displayed code to confirm; pressing
Enter with anything else cancels the review. Input prepared before a review can
match its code by chance, roughly 1 in 9,000 per guess. The TUI rejects paste events reported by the terminal. In the CLI and
in the TUI without bracketed paste, a code pasted after it is shown arrives as
ordinary input. Terminal scrollback can retain the displayed answer.
A submission requires one day and one part and has no force option.
The current session must have a locally verified account binding. Run
`aoc auth status --verify` to establish a missing binding. History and
reconciliation make no Advent of Code requests. Runner-based submission
requires cached input for the selected puzzle. If the cache is missing,
run `aoc fetch` first or submit in your browser. The toolkit makes no
HTTP request while preparing the answer or waiting for confirmation.
Before a CLI POST, the toolkit checks that the current token and its local
account binding still match the session used for review. A changed or
unreadable session or binding requires a new review. The TUI does the same: its
Send rechecks the reviewed token and account binding, so a replaced token or a
different account requires a new review.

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
key. Plaintext answers and response bodies are not stored.

### History can reveal answers

Treat submission history as answer data, not as anonymous metadata:

- A too-high or too-low rejection of an integer is stored as a numeric bound one
  below or one above the guess. Together with the recorded outcome it gives the
  rejected guess exactly. The state file alone is enough; no key is needed. The
  bounds also narrow down where the correct answer lies.
- Fingerprints are kept for rejected and unresolved attempts. The key lives
  beside the state in `fingerprint.key`, so anyone with the whole directory can
  test candidate answers against them. Short or numeric answers are easy to
  find that way, including an unresolved answer that may have been correct.

`aoc submit history` does not print answers, but do not share or publish the
directory or its files. The store rejects symlinks or unexpected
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

If the local history cannot be read, calendar stars already earned are still
shown, other stars read as unknown and no completion percentage is given.
`aoc progress` prints a warning, and the README is left unchanged rather than
rewritten from incomplete data.

## Transport

The transport uses the same request coordinator as input and calendar
requests, including shared backoff on HTTP 429 and 403. It sends at most one
POST per confirmation, follows no redirects, and reads a bounded response.
A confirmed POST is refused immediately if another request holds the
coordinator lock or the shared spacing (180 seconds between any two
requests) or backoff window is active.
That refusal leaves submission history and the account cooldown unchanged.
History reads the shared cooldown or unfinished request state from disk.

A POST counts as not sent only when delivery can be ruled out. Examples
include a failed session recheck, a coordinator refusal, or an HTTP client
failure to build the request or establish the connection. A timeout or
dropped connection after sending is ambiguous. The reservation and hold stay
until you check the puzzle page and reconcile. See
[request recovery](responsible-automation.md#request-recovery) if the shared
coordinator reports an unfinished request.

Submission resolves the bound session after the solver exits. The toolkit
removes the session environment variable from solver subprocesses and does
not export values it reads from `.env`. A solver runs with your filesystem
permissions and can open project files itself.

## Which builds can submit

`LIVE_SUBMISSION_ENABLED` is fixed at compile time, with no runtime flag,
environment variable or configuration override. It is on in release-profile
builds with the `cli` feature (part of the default features): GitHub release
archives, Homebrew, the shell installer, `cargo install` and your own
`cargo build --release`. It is off in debug builds and in the library's unit tests. The gate follows the build
profile, so `cargo test --release` builds an `aoc` that can submit.

The request interval, cooldowns and duplicate checks are local files that the
user owns. They guard against accidents, not against a user who deletes them or
points `HOME` or `XDG_*` at another directory. A maintainer can
compile a debug build with it for one controlled check, described in
[maintainer live validation](live-validation.md). The reasoning and the
remaining conditions are in the [activation plan](submission-activation.md).

Offline process tests exercise the terminal requirement and browser fallback,
the CLI flag surface, and normal run, test, watch and benchmark workflows.
Loopback fixtures exercise the submission lock across processes,
restart-persistent cooldowns, single-request behavior, and star updates. These
tests use synthetic data. Server response wording, final-day behavior and a real
submission are not covered by them.

| Assumed response | Classified as |
| --- | --- |
| Article starts `That's the right answer` | correct |
| Article starts `That's not the right answer`, optionally followed by `your answer is too high` or `too low` | incorrect, too high, too low |
| Article starts `You gave an answer too recently` | cooldown |
| Article starts `You don't seem to be solving the right level` | already solved |
| HTTP 401 or 403, or 400 containing `please log in` | authentication required |
| HTTP 404 containing `before it unlocks` | locked |
| HTTP 429 | cooldown |
| Anything else | unknown, kept as an uncertain attempt |

Wait times are read from phrases of the form `You have 1m 30s left to wait` and
`please wait 5 minutes before trying again`; their exact wording is also
unverified. The already-solved wording does not prove that the star was earned
by this account's answer, so it awards no star.

The final-day rules are assumptions too: 25 days through 2024 and 12 days from
2025, no answer submission for final-day Part 2, and a correct final-day Part 1
response worded like any other. If the site differs, the toolkit may refuse a
submission or record it as unknown.

[#61]: https://github.com/KyrboForge/aoc-toolkit/issues/61
[#64]: https://github.com/KyrboForge/aoc-toolkit/issues/64
