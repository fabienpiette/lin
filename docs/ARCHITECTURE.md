# Architecture

This document describes the high-level architecture of `lin`. If you want to familiarize yourself
with the codebase, you are in the right place. For what the commands do, read the README.

## Bird's Eye View

`lin` is a single Rust binary that reads and updates Linear issues through Linear's GraphQL API.
Input is a command line (`lin list --state Todo`, `lin set ENG-1 --status done`), an API key
from `LINEAR_API_KEY` or `~/.config/lin/config.toml`, and sometimes the current git branch. Output
is plain text on stdout (tab-separated rows, an issue view, or `--json`), messages on stderr,
and an exit code (0 ok, 1 error, 2 ambiguous match).

Every run is one short, blocking pass: parse arguments, load the key, send one to a few GraphQL
requests, print, exit. There is no cache, no background work and no state between runs.

Reading commands (`search`, `list`, `show`, `comments`, `branch`, `id`, `prs`, `open`, `me`) are a
query and a render. The one writing command, `lin set`, is the only part with real logic:

```
resolve the issue ─► fetch its team's states, users, labels, projects, cycles (the Context)
   ─► turn typed names into ids (or a menu picks them) ─► one issueUpdate mutation
   ─► fetch the issue again ─► print what changed, and fail if a requested value is missing
```

## Code Map

Ordered from the entry point down to the network.

### `src/main.rs`, `src/cli.rs`

`cli.rs` declares every command and flag with clap's derive (`Cli`, `Cmd`, `Filters`, `SetArgs`).
`main.rs` loads the config, builds the `Client` and dispatches each `Cmd` to its function. It
also applies defaults that depend on several flags, such as "no filter means my open issues" for
`lin list`.

### `src/config.rs`

Finds the API key: the environment variable first, then the TOML file, which it refuses when the
file is readable by anyone but its owner. Holds the optional `default_team`.

### `src/commands.rs`

One function per reading command: build the variables, call the client, print rows, the issue
view or JSON. List grouping (`--group-by project`) happens here, after the fetch.

### `src/issue_ref.rs`

Turns a command's optional issue argument into a fetched `Issue`: an identifier is normalized
(`eng-1` → `ENG-1`); no argument asks `git symbolic-ref` for the branch, then Linear for the issue
linked to it. `Issue` (the `IssueDetail` response) is the issue shape `show`, `set` and
`--json` all share.

### `src/filter.rs`

Builds Linear's `IssueFilter` from a `Spec` (team, states, assignee, label, cycle). The
`issue_filter_builder!` macro generates the same builder for `search` and `list`, because each
generated query module has its own, identically shaped `IssueFilter` type.

### `src/set.rs`, `src/resolve.rs`, `src/pick.rs`

`lin set`. `set.rs` drives it: `run` fetches the `Context` (`load_context`), resolves, and
`apply` sends the mutation, re-reads the issue and prints the diff. `resolve.rs` is the matching
logic: `match_name` (exact, then unique prefix, else `Ambiguous`), `resolve` (typed names to a
`Request`), `to_input` (the mutation input, skipping values already set), `diff` and `unmet`
(what changed, and what was asked but did not happen). `pick.rs` is the interactive menu built on
`inquire`; it fills the same `Request` and hands it to `set::apply`.

**Architecture Invariant:** `resolve.rs` never touches the network or the terminal. It takes a
`Context` and returns values or errors, so the whole matching logic is unit-tested without a
server. Fetching belongs in `set.rs`, prompting in `pick.rs`.

### `src/render.rs`, `src/prs.rs`, `src/clipboard.rs`

Output. `render.rs` formats list rows (`Row`, `row_line`), group headings, the issue view
(`render_show`) and comments, with Markdown through `termimad` on a terminal. It owns `clean`,
which strips control characters. `prs.rs` reads pull requests out of issue attachments, whose
status sits in untyped `metadata`. `clipboard.rs` shells out to `wl-copy`, `xclip` or `xsel`.

### `src/client.rs`, `src/queries.rs`, `queries/`, `schema.graphql`

The network. `queries/*.graphql` holds one operation per file; `queries.rs` turns each into a
typed Rust module with `graphql_client`'s derive, checked at build time against
`schema.graphql`, Linear's public schema (refreshed by `scripts/update-schema.sh`).
`client.rs` sends them: `Client::query` for typed variables, `Client::query_json` for
hand-built ones, and `LinError` maps HTTP statuses and GraphQL `errors` to short messages.

**Architecture Invariant:** `client.rs` is the only module that does HTTP, and it is blocking.
Nothing else imports `reqwest`.

### `tests/`

Integration tests, one file per command or concern (`list.rs`, `set.rs`, `escapes.rs`,
`complexity.rs`, …). Each runs the real binary against a `mockito` server through
`LIN_API_URL`, with an empty `HOME` and a fake key; helpers are in `tests/common/mod.rs`.

## Invariants

- **No text from Linear reaches the terminal unfiltered.** Titles, names, comments and even API
  error messages are written by other people, so everything printed goes through
  `render::clean` (or `one_line` for list columns). `tests/escapes.rs` guards it.
- **The API key never appears in arguments or output.** There is no `--api-key` flag (shell
  history), the config file must be private, and network errors are printed with the URL stripped
  (`reqwest` errors never include headers).
- **A query that names a field Linear does not have fails the build, not a run.** Add fields to
  the `.graphql` files, never by parsing untyped JSON. The single exception is PR status in
  `prs.rs`, which shows `unknown` when its key is missing.
- **Nested connections in list queries are bounded** (`labels(first: 20)`). Linear rejects a
  query over 10,000 complexity points and counts an unbounded connection as 50; `--limit 250`
  must still fit. `tests/complexity.rs` guards it.
- **`lin set` never guesses and never reports what it did not do.** An ambiguous name is an
  error that lists the candidates and sends nothing (exit 2). After the mutation, what is printed
  comes from a fresh read of the issue, not from what was sent.
- **Labels are only ever added or removed, never replaced as a set,** so a label someone else
  added between the read and the write survives.

## Cross-Cutting Concerns

**Errors.** Functions return `anyhow::Result`; network failures are `LinError` variants with a
fixed message. `main` prints `lin: <message>` on stderr and exits 1. Commands that can be
ambiguous return an `ExitCode` themselves to use 2.

**Output.** Data goes to stdout, everything else (notes, menu titles, copy confirmations) to
stderr, so pipes stay clean. Rows are tab-separated with the ID first and `-` for an empty value.
Color only when stdout is a terminal and `NO_COLOR` is unset. `--json` prints the generated
response types as they are, with serde.

**Configuration.** Read once in `main`; only the key and `default_team` exist. `LIN_API_URL`
overrides the endpoint, for tests.

**Testing.** Pure logic (`resolve`, `render`, `prs`, `config`, `issue_ref::parse_identifier`)
has unit tests in the module; `filter` is covered only through the integration tests. Everything that crosses the binary boundary is an integration test against the mock
server, asserting on the GraphQL variables sent and on stdout, stderr and the exit code. New
behavior starts with a failing test.

## A Typical Change

Adding a filter to `lin list`, as `--cycle` was added:

1. If the response needs a new field, add it to `queries/list_issues.graphql`; the build checks
   it against `schema.graphql`.
2. Add the flag to `Cmd::List` (or to `Filters`, if `search` takes it too) in `src/cli.rs`.
3. Add the value to `filter::Spec` and set the matching `IssueFilter` field in
   `issue_filter_builder!` in `src/filter.rs`.
4. Pass it through in `src/main.rs`, and include it in the "no filter given" check if it is a
   filter.
5. Change the output, if any, in `src/commands.rs` and `src/render.rs`.
6. Test in `tests/list.rs`: assert the variables sent with `Matcher::PartialJson`, and the output.
7. Update the `lin list` row in the README.
