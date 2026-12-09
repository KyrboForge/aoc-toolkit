# Security policy

This project is pre-release. Security fixes are prioritized for the current development branch.

Please report vulnerabilities privately through GitHub private vulnerability reporting if enabled; otherwise contact a repository maintainer privately. Do not include real Advent of Code session cookies, private puzzle inputs, or exploit details in public issues.

The toolkit should use platform-appropriate secure credential storage, allow explicit secret injection for development and CI without promising headless server support, and never write session credentials to generated project files or logs. Authentication is implemented. See the [credential backend verification table](docs/authentication.md#credential-backends) for the current manual testing status.

For repository privacy checks, Git hooks, and leak remediation in solution projects, see [the privacy guide](docs/privacy.md).
