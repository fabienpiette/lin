# lin

**Read and update Linear issues from the terminal:** search, list, show an issue with its comments
and pull requests, copy its ID or git branch name, and change its status, priority, assignee,
labels, project or cycle.

```console
$ lin list --assignee me --state "Todo,In Progress" --cycle current --sort created --group-by project
Billing migration (1)
ENG-212	Todo	Sync discrepancy for usage-based plans	jane	billing,type: bug

No project (2)
ENG-245	In Progress	Webhook retries never stop on a disabled connection	jane	-
ENG-198	Todo	Add date filters to the List People endpoint	jane	api

$ lin set ENG-245 --status "in review"
status: In Progress → In Review
```

## Quick start

```sh
cargo install --git https://github.com/fabienpiette/lin --root ~/.local   # installs ~/.local/bin/lin
export LINEAR_API_KEY=lin_api_...        # Linear: Settings → Security & access → Personal API keys
lin list                                 # your open issues
lin show ENG-123
```

## Features

- **Pipes cleanly.** Lists are tab-separated with the ID first (`cut -f1`, fzf), and most commands
  take `--json` for `jq`.
- **Knows your branch.** Without an ID, commands use the issue Linear links to the current git
  branch.
- **Changes an issue in one update,** by flag or from an interactive menu, then reads it back and
  prints what really changed, including what Linear changed on its own.
- **Never guesses.** A name that matches several values is an error listing them; nothing is sent.
- **Safe with other people's text.** Control characters from Linear never reach your terminal, and
  the API key never lands in your shell history.

## Install

**Prerequisites:** Linux, and a stable Rust toolchain that supports edition 2024 (the repo pins
1.100.0 in `.tool-versions`, for asdf). See [Known issues](#known-issues) for other systems.

```sh
# From GitHub
cargo install --git https://github.com/fabienpiette/lin --root ~/.local   # installs ~/.local/bin/lin

# From a clone
git clone https://github.com/fabienpiette/lin && cd lin
cargo install --path . --root ~/.local
```

Without `--root`, cargo installs to `~/.cargo/bin`. With asdf, a plain `cargo install` puts the
binary in asdf's Rust directory, which is only on the PATH where a Rust version is set;
installing to `~/.local/bin` makes `lin` work in every directory.

### API key

Create a personal API key in Linear: **Settings → Security & access → Personal API keys**.
A read-only key is enough for everything except `lin set`, which needs write access; with a
read-only key `lin set` says so and changes nothing.

Give it to `lin` in one of two ways:

- the `LINEAR_API_KEY` environment variable (wins when both are set), or
- `~/.config/lin/config.toml` (or `$XDG_CONFIG_HOME/lin/config.toml`):

  ```toml
  api_key = "lin_api_..."
  default_team = "ENG"   # optional: applied to search, list and id <text> when --team is not given
  ```

  The file must be readable only by you (`chmod 600`); `lin` refuses it otherwise.

There is no `--api-key` flag, so the key never lands in your shell history. Check the setup with
`lin me`.

## Usage

```sh
# Find an issue and show it
lin show "$(lin search "duplicate workspace" | fzf | cut -f1)"

# My Todo and In Progress issues in the current cycle, newest first by creation, per project
lin list --assignee me --state "Todo,In Progress" --cycle current --sort created --group-by project

# Start work on a git branch named the way Linear expects
git switch -c "$(lin branch ENG-123)"

# Change the current branch's issue
lin set --status "in review" --assignee me
```

For every option: `lin <command> --help`.

### Commands

| Command | What it does |
|---|---|
| `lin search <text> [--team KEY] [--state NAME[,NAME]] [--assignee me\|NAME] [--limit N]` | Issues matching the text, one per line. `--state` takes several names (repeat it or use commas) and matches any of them. |
| `lin list [--team KEY] [--state NAME[,NAME]] [--assignee me\|NAME] [--label NAME] [--cycle current\|N] [--sort updated\|created] [--group-by project] [--limit N]` | Issues by filter, newest first by update (`--sort created`: by creation). With no filter: your open issues. `--state` matches any of several names. `--cycle current` is the team's active cycle. `--group-by project` prints a `Project (count)` heading per project, sorted by name, with `No project` last. When the list fills `--limit`, a note on stderr says there may be more. |
| `lin show [ID]` | Status, priority, assignee, labels, team, project, cycle, parent issue, sub-issues (first 50), URL, branch, PRs, description and comments. `--json` includes `parent` and `children`. |
| `lin comments [ID]` | Only the comments, oldest first. |
| `lin branch [ID] [-c]` | Linear's git branch name; `-c` copies it. |
| `lin id <ID or text> [-c]` | The issue's identifier. With text, it copies only when exactly one issue matches. |
| `lin prs [ID]` | Linked GitHub pull requests: number, status, title, URL. |
| `lin set [ID] [--status NAME] [--priority P] [--assignee me\|NAME\|none] [--add-label NAME]... [--remove-label NAME]... [--project NAME\|none] [--cycle current\|next\|N\|none]` | Change the issue in one update. No flag: an interactive menu. See [Changing an issue](#changing-an-issue). |
| `lin open [ID]` | Open the issue in the browser. |
| `lin me` | Who the API key belongs to, and their teams. |

Without an `ID`, `show`, `comments`, `branch`, `prs`, `set` and `open` use the issue Linear links to the
current git branch. IDs are case-insensitive (`eng-123` works).

`search`, `list`, `show`, `comments`, `prs`, `set` and `me` accept `--json` for `jq`.

Lists are tab-separated with the ID first, so they work with fzf (see the first usage example).
Colors are off when the output is not a terminal or `NO_COLOR` is set.

### Changing an issue

```sh
lin set ENG-123 --status "in review" --priority high --assignee me
lin set --add-label bug --remove-label ux --cycle current   # the current branch's issue
lin set ENG-123                                             # menu: pick values, then Save
```

- Values are names from the issue's team, matched case-insensitively: an exact name first, then
  a unique prefix (`--status rev`). A name that matches several values is an error listing them;
  nothing is guessed. Users match on display name or full name. Two labels with the same name are
  told apart as listed in that error: `--add-label "bug (ENG)"` or `"bug (workspace)"`.
- `--priority`: `none`, `urgent`, `high`, `medium`, `low`, or `0`-`4`.
- `--cycle`: `current`, `next`, a number or a name. A number is matched exactly (`10` is never
  cycle 105) and also finds past cycles.
- `none` clears the assignee, project or cycle. Labels change only through `--add-label` and
  `--remove-label`, so labels someone else added meanwhile are kept.
- All changes go in one update. Afterwards `lin` reads the issue again and prints one line per
  property that changed (`status: Todo → In Review`). A change Linear made on its own, such as
  adding the current cycle when work starts, ends with `(by Linear)`. A value you asked for that
  is not on the issue afterwards is an error.
- A value equal to the current one prints `status: already In Review` and is not sent.
- `--json` prints the updated issue in the same shape as `lin show --json`.
- With no flag, `lin set` needs a terminal: it opens a menu with the current values; pick a
  property, pick its new value (type to filter), then Save. Esc or Cancel sends nothing.
- Team cannot be changed.

### Exit codes

| Code | Meaning |
|---|---|
| 0 | ok |
| 1 | error (bad key, not found, rate limit, network) |
| 2 | `lin id <text>` matched several issues (listed, nothing copied), or a `lin set` value matched several (listed, nothing sent) |

## Known issues

- Linear limits `searchIssues` to 30 requests per minute.
- A PR's status comes from free-form attachment metadata. When the expected key is missing,
  `lin` shows `unknown` rather than a blank.
- Copying (`-c`) uses `wl-copy` (Wayland), `xclip` or `xsel`, whichever is installed.
- `lin open` runs `xdg-open`, so it needs a desktop that provides it (Linux).
- Built and tested on Linux only. It does not build on Windows (the config file's permission
  check is Unix-only). On macOS it should build, but `lin open` and `-c` expect the Linux tools
  above.

## Development

```sh
cargo test                  # integration tests run the binary against a mock server (LIN_API_URL)
scripts/update-schema.sh    # refresh schema.graphql from Linear's public SDK repo
```

Queries live in `queries/*.graphql` and are checked against `schema.graphql` at build time.
For where things live and the rules the code keeps, read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

Issues and pull requests are welcome. CI runs `cargo fmt --check`, `cargo clippy --all-targets
-- -D warnings` and `cargo test`; run them before opening a pull request. Report security
problems privately, as described in [SECURITY.md](SECURITY.md).

## Acknowledgments

`schema.graphql` is Linear's public GraphQL schema, from the
[linear/linear](https://github.com/linear/linear) SDK repository. `lin` is not affiliated with
Linear.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT), at your option.
