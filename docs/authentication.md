# Authentication

## Set up a session

```sh
aoc setup
```

Setup checks the effective session and prompts for your Advent of Code session cookie if needed. Use `aoc setup --manual` to skip automatic browser launch. Use `aoc auth login --manual` to replace the stored session without opening the browser. For instructions on locating the cookie and entering it at the hidden prompt, use `aoc auth login --help`. Login stores the session in the system credential store. Keep the cookie out of command arguments, logs, version control, and AI prompts. See [privacy safeguards](privacy.md).

```sh
aoc auth status           # Check the effective source and cached account locally
aoc auth status --verify  # Explicitly verify the session with Advent of Code
aoc auth logout           # Remove the stored credential
```

Status does not print the token. A local account association says nothing about whether the server still accepts the token. Login and logout manage the credential store only. Environment and dotenv overrides remain active until you remove or change them.

## Session precedence

Session-consuming operations resolve the first configured source in this order:

1. `SESSION_ID` in the process environment.
2. `SESSION_ID` in the nearest `.env` found from the current directory upward.
3. The system credential store.

An invalid override or malformed dotenv configuration fails closed. Setup does not replace a rejected override with a stored credential that would remain inactive. A validly formatted session and a known account binding allow cached input use offline. The global CLI passes the prepared input directory to the local runner and removes `SESSION_ID` from its environment. Values read from `.env` are never exported by the CLI. Local solvers run with your filesystem permissions.

## Credential backends

| Platform | Backend | Verification |
| --- | --- | --- |
| macOS | Keychain | Manually verified in development on ARM64. Final release smoke test pending. |
| Windows | Native credential store | Manual verification pending. |
| Linux desktop | Native credential backend, requiring an available credential service | Manual verification pending. |
| Headless / CI | Explicit `SESSION_ID` override | Synthetic offline integration tests. Live headless authentication remains unverified. |

Cross-platform CI covers builds and synthetic workflows. Desktop credential-store integration requires manual checks. An explicit session override lets input acquisition and status skip the credential store. The toolkit has no plaintext credential-store fallback.

## Browser integration

Manual or browser-assisted login needs no extension. Native messaging host registration through `aoc browser` is experimental and macOS-specific. Run `aoc browser --help` for the available registration commands.
