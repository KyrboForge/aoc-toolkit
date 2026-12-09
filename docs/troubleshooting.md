# Troubleshooting

| Situation | What to check |
| --- | --- |
| The CLI cannot find `aoc.toml`. | Run from the project directory or one of its descendants. Check [project discovery and schema](configuration.md#project-configuration) if an existing file cannot be read or is invalid. |
| Initialization cannot infer a package name. | Follow the [custom package-name option](rust-projects.md#create-a-project-and-add-a-day). |
| Day scaffolding cannot infer a puzzle day. | Pass an explicit day using the [scaffolding options](rust-projects.md#create-a-project-and-add-a-day). |
| The CLI reports a missing, invalid, or rejected session. | Check [session precedence](authentication.md#session-precedence). Correct or remove an override before relying on a stored credential. Use explicit verification when you need to check server validity. |
| Browser launch fails during login. | Use the [manual login option](authentication.md#set-up-a-session). |
| The system credential store is unavailable. | Check whether the desktop credential service is running. For development or CI, see the [explicit session override](authentication.md#credential-backends). |
| The cache override is rejected. | Use an absolute path for `AOC_TOOLKIT_CACHE_DIR`. See [environment variables](configuration.md#environment-variables). |
| A request is deferred or blocked after an interruption. | Wait the reported cooldown. For an unfinished request, follow [request recovery](responsible-automation.md#request-recovery). |
| Fetch reports an unavailable or locked puzzle. | Check the edition and day against the [unlock calendar](cli.md#fetch-inputs). Before the current year's event, select an earlier edition. |
| A TUI result asks for an updated runner or benchmarking reports an older runner. | Update the dependency named by `runner.manifest` and refresh its lockfile. See [upgrading an existing project](installation.md#upgrading-an-existing-project) and [execution report compatibility](structured-execution.md). |
| A watch cannot read the cached input or detects changed project settings. | See [watch mode](watch.md) for when to fetch separately and when to restart. |
| The tests report that none ran. | Check the [test filters and ignored example stubs](rust-projects.md#test-puzzle-examples). |
