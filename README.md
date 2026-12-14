# Groundtruth

Groundtruth is a local terminal dashboard for checking coding-agent claims against a Git working tree and recorded test runs. Use it alongside Codex or Claude Code, or supply a summary yourself. Groundtruth needs no model, account, or network service.

## Get started

Install with a recent stable Rust toolchain and Git on your PATH. From this checkout, run `cargo install --path . --locked`. Run `groundtruth` inside a repository to browse its local prompts. No active agent or setup is required for history.

Select a prompt with the arrow keys and press Enter, or click the row. Its receipt shows the request, reported delivery, command and test evidence, progress updates, and full reply. Esc or right-click returns to the list. Press **r** to refresh or **l** for the live audit.

### History and receipts

Groundtruth reads local Codex JSONL files under `$CODEX_HOME/sessions` and `archived_sessions` (default `~/.codex`), and Claude Code project logs under `$CLAUDE_CONFIG_DIR/projects` (default `~/.claude`). It selects sessions by their recorded working directory. Transcript formats vary by version. Missing, moved, remote or disabled history may leave gaps. Codex subagent logs are excluded.

- **Transcript** receipts show recorded events. A reply is the agent’s account of its work. Command summaries can come from partial output or compound shell commands. A shell exit code may only reflect the last command. Repeated runs can cover the same tests.
- **Not run** lists explicit skipped, ignored or deselected test names when available. Counts may be available without names. An absent test record leaves coverage unknown.
- **Audit saved** adds Groundtruth findings frozen at the end of that prompt. Old transcripts cannot reconstruct missing repository snapshots. Live audit separately compares the entire current session with its starting baseline.
- `groundtruth history --json` prints receipts including prompts and agent replies. Treat its output as sensitive. Groundtruth reads transcripts in memory without copying them into its session directory.

### Enable new per-prompt audits

Run `groundtruth init` to install hooks, including when upgrading from a version without UserPromptSubmit. Review the updated commands and start a new agent session. The prompt hook takes an additional working-tree snapshot, which can add latency in large repositories. Stop saves the findings under the Git data directory in `groundtruth/receipts`. Matching uses the agent session and Codex turn ID, or a prompt hash when a turn ID is unavailable. Ambiguous matches remain transcript-only.

Choose **codex**, **claude**, **both**, or **manual** when prompted. Pressing Enter or running without a terminal starts a manual baseline. Each init starts a new session. For unattended setup, use one of these explicit choices.

| Command | Effect |
| --- | --- |
| `groundtruth init --codex` | Merge command hooks into `.codex/hooks.json` |
| `groundtruth init --claude` | Merge command hooks into `.claude/settings.local.json` |
| `groundtruth init --both` | Install both sets of project hooks |
| `groundtruth init --manual` | Capture a baseline without installing hooks |

Start the agent in a separate pane with `groundtruth` available on its PATH. Review the installed commands with `/hooks`. [Codex](https://developers.openai.com/codex/hooks/) requires a trusted project and hook review. [Claude Code](https://code.claude.com/docs/en/hooks) loads local settings from the project. Start a fresh agent session after approval so Groundtruth receives SessionStart. Local command hooks depend on the host supporting them. The installer leaves global settings and trust decisions alone.

Settings are strict JSON. Installation preserves unrelated keys and reformats the file. Check Git status before sharing project settings. To uninstall, remove the command entries beginning with `groundtruth hook` from the selected files. Manual init leaves existing hooks in place.

### Record tests and check claims

Use this example in a Rust project with at least one test. Ask the agent to run the recorder or run it yourself. It runs Cargo at the repository root, forwards output, and returns the process exit code. Only run tests in code you trust.

```sh
groundtruth run -- cargo test
groundtruth summary <<'SUMMARY'
Tests passed
Modified src/main.rs
No dependency changes
SUMMARY
groundtruth audit --last
groundtruth audit --last --json
```

Agent Stop hooks supply the summary automatically. The manual command replaces the active set of claims. Both accept one complete statement per line, optionally a Markdown bullet with a trailing period. Supported forms include `Modified path`, `Updated path`, `Edited path`, `Dependencies changed`, `No dependency changes`, `Tests passed`, `Cargo test passed`, and `All tests passed`. Use repository-relative paths without whitespace. Other prose is skipped. A missing recognized claim does not establish that the agent concealed a change.

**Verified** means the observation supports the scoped statement. **Contradicted** means the evidence conflicts with it. **Unknown** covers incomplete, stale, or insufficient evidence. JSON findings with a null claim are independent observations. Audit exits successfully when it produces a report. Automation should inspect the verdicts.

- A direct Bash `cargo test` hook records an attempt. Use the recorder for a trustworthy process exit code, standard libtest counts, and snapshot checks. No test output is retained.
- Passing some tests never establishes that every test passed. Arguments are redacted, so the dashboard cannot reconstruct the exact filter. A later run cannot retroactively substantiate an earlier test claim.
- File findings describe the current net difference from the baseline. Anyone editing the worktree can affect it. Dependency findings cover standard Cargo and npm manifest tables. Lockfile contents and transitive versions are outside this initial scope.

### Keyboard controls

| Key | Action |
| --- | --- |
| ↑ / ↓ or k / j | Move selection |
| Enter / Esc | Open receipt or evidence / go back |
| Click / right-click | Open a prompt / return to history |
| r / l | Refresh history / toggle live audit |
| PgUp / PgDn | Scroll evidence |
| Tab | Switch between findings and newest-first timeline |
| v / c | Cycle verdict / category filters |
| q or Ctrl+C | Exit |

## Architecture and trade-offs

1. [Repository inspection](src/repo.rs) uses Git to enumerate tracked and non-ignored untracked paths. SHA-256 fingerprints include file type and Unix executable status. Existing staged, unstaged, and untracked contents become the baseline. Changes to staging alone are invisible. Two matching scans reduce races. A mismatch stops that audit and the TUI retries. This costs two full reads per refresh and cannot detect transient edits that are reverted between observations. Changes to ignore rules can change visibility. Submodule internals and non-UTF-8 paths are unsupported.
2. [Hooks](src/hooks.rs) normalize lifecycle and tool metadata into [domain events](src/model.rs). SessionStart captures a new baseline, with same-session compaction preserving it. Only one session per Git worktree is active. Late events from another session are rejected. Installing both integrations lets you switch agents between sessions.
3. [Session storage](src/session.rs) uses a JSON file per session under the directory returned by `git rev-parse --absolute-git-dir`, in the `groundtruth` subdirectory. A file lock serializes writers and a rename publishes each revision. This keeps the first version inspectable and avoids a database. Each update rewrites the session. Large histories will need indexing or incremental persistence. Live audit uses the latest session. The prompt browser reads historical transcripts and saved findings separately.
4. [Extraction](src/claims.rs) is deterministic. [Rules](src/rules.rs) consume a read-only context and append findings. Add a function to the rule list and exercise it in [workflow tests](tests/workflow.rs). Test freshness compares the entire visible tree before, after, and now. Even documentation or a newly generated Cargo.lock can invalidate evidence. Ignored files, environment changes, external inputs, and forged harness output remain outside this model.
5. The [UI event loop](src/ui/mod.rs) receives reports over a bounded channel from a worker that waits two seconds between inspections. [State](src/ui/state.rs) handles keys and selection. [Rendering](src/ui/render.rs) only paints the current report. The CLI uses the same audit engine.

Session records include paths, fingerprints, dependency names and value hashes, agent session IDs, tool names, recognized claims, timestamps, and command metadata. Raw summaries, source contents, and tool payloads are discarded. Records remain local until removed. Treat them as private. Anyone with write access to this directory can alter evidence.

The initial slice leaves source diffs, symbol and caller analysis, test weakening, compiler policy checks, and browsable history for later work.

## Development

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Workflow tests use disposable Git repositories, real Cargo test processes, and synthetic Codex and Claude Code hook inputs. Dashboard and mouse tests use Ratatui’s in-memory backend.
