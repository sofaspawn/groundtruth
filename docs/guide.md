# Groundtruth usage and development guide

Groundtruth is a local terminal dashboard for checking coding-agent claims against a Git working tree and recorded test runs. Use it alongside Codex or Claude Code, or supply a summary yourself. Passive verification needs no model, account, or network service. [Active verification and optional planning](../VERIFICATION.md) can investigate missing evidence.

## Get started

Install with a recent stable Rust toolchain and Git on your PATH. From this checkout, run `cargo install --path . --locked`. Run `groundtruth` from any directory to open the project selector.

- Use **j/k** or the arrows to select a project. **Enter** opens its monitoring dashboard without resetting the baseline. **Esc** returns to the selector.
- Press **a** to add a Git worktree. Type or paste part of a directory path. **↑/↓** select a suggestion and **Tab** fills it in, including the trailing slash. **Enter** uses the selected folder or the typed path. Leave the field empty and press Enter for the current directory. Start a folder name with `.` to include hidden directories. Subdirectories resolve to the Git root. Select manual setup to capture a baseline without agent hooks.
- Press **s** to configure an existing project. Codex and Claude Code integrations show their settings paths before installation. Press **y** to approve or **n** to cancel.
- Press **d** and then **y** to remove a saved path. Hooks, working files and session data stay in place. Add the path again to reopen it.
- Press **r** to reload the list, **g/G** to jump to the first or last entry, and **q** to quit. The compact layout supports terminals down to 44 columns by 15 rows.

The local list lives in `$XDG_STATE_HOME/groundtruth/projects.json`, defaulting to `~/.local/state/groundtruth/projects.json`. CLI initialization also registers a project. On first launch the selector looks for earlier Groundtruth sessions in the current worktree, immediate siblings (or child directories when launched outside a worktree), and immediate children of `~/Projects`. Add older projects elsewhere by path. The import runs once so removed projects stay removed.

The dashboard checks the selected repository in the background. Press **l** to inspect the live audit and **r** to refresh local prompt history. No agent needs to be running to review prior work.

Each prompt has a ledger. Select a row and press Enter or click it. Verdicts count recognized claims only. A changed file, skipped job or shell command never earns a successful claim on its own.

| View | What to check |
| --- | --- |
| **1 Claims** | Contradictions first, followed by unknowns and verified statements. Select a statement to see its source, supporting evidence and limits. |
| **2 Review** | Missing path mentions, dependency changes without a recognized declaration, test integrity warnings, skipped jobs and coverage gaps. Review items may overlap claims. |
| **3 Tests** | Per-command results, including named passes, failures and explicit skips where available. Retries stay separate. |
| **4 Files** | Observed file operations, fingerprints and dependency evidence. |
| **5 Requests** | Explicit requirements extracted from the original prompt, with source lines and independent checks where available. |
| **6 Active** | Dated observations and proposed checks. These have their own scope and never change the historical claim totals. |

Use **a** on a supported finding or **A** for up to four supported checks across the agent session. **D** tests the running Groundtruth welcome flow. Inspect the proposed actions, then press **y** to authorize or **Esc** to cancel. **x** cancels execution. Use **v** for verdicts and **m** for methods. Selecting a category resets filters. [See examples and system requirements](../VERIFICATION.md).

### Where evidence comes from

Groundtruth reads local Codex JSONL files under `$CODEX_HOME/sessions` and `archived_sessions` (default `~/.codex`), and Claude Code project logs under `$CLAUDE_CONFIG_DIR/projects` (default `~/.claude`). It selects sessions by their recorded working directory. Transcript formats vary by version. Missing, moved, remote or disabled history may leave gaps. Codex subagent logs are excluded.

- **Prompt snapshots** compare the visible files at prompt submission and completion. Live audit uses the pending prompt baseline while it exists and the full session otherwise.
- **Observed commits** can recover a partial comparison for older sessions. Groundtruth looks for oneline Git log results, resolves hexadecimal IDs locally and compares the first and last observed commits if they form an ancestor range. It never checks out a revision or runs transcript commands. The commits may cover only part of a turn, include unrelated work or omit dirty files. A linked file check verifies only that a regular file existed at the observed commit.
- **Recorded output** can corroborate a numeric test claim or a linked GitHub Actions run. A pass count is scoped to the matching summary. A shell exit code may reflect only the last step. The output does not prove complete coverage or freshness. A successful workflow may include skipped jobs.
- **Review signals** use file paths and line patterns in common test files up to 4 MiB. Fewer test declarations, assertions or explicit comparisons, new constant assertions and additional skip markers merit inspection. Refactors can trigger these rules, and they can miss changes in meaning. A path absent from the final reply may have been described without its filename.
- **Privacy** · `groundtruth history --json` includes the underlying prompt and reply alongside findings, per-command results and verdict totals. Treat the output as sensitive. The TUI keeps transcript text out of the main view and shows relevant excerpts in the evidence pane.

### Enable new per-prompt audits

Use **s** in the selector or run `groundtruth init` inside a repository to install hooks, including when upgrading from a version without UserPromptSubmit. Review the updated commands and start a new agent session. The prompt hook takes an additional working-tree snapshot, which can add latency in large repositories. Stop saves the findings under the Git data directory in `groundtruth/receipts`. Matching uses the agent session and Codex turn ID, or a prompt hash when a turn ID is unavailable. Ambiguous matches remain transcript-only.

Choose **codex**, **claude**, **both**, or **manual** when prompted. Pressing Enter or running without a terminal starts a manual baseline. Each CLI init starts a new session. The TUI reuses an existing baseline. For unattended setup, use one of these explicit choices.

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

Agent Stop hooks supply the summary automatically. The manual command replaces the active set of claims. Both support Markdown lists and common compound statements. Headings, code blocks, quoted examples and incidental sections are filtered before extraction. Supported forms include `Modified path`, `Updated path`, `Edited path`, `Dependencies changed`, `No dependency changes`, `Tests passed`, `Cargo test passed`, and `All tests passed`. Use repository-relative paths without whitespace. The recorder also recognizes numeric counts such as `12 tests passed` and single-path additions and deletions. The [historical ledger](../src/history/ledger.rs) additionally reads verification tables, linked artifacts and selected completion statements. Unsupported prose may be skipped. A missing recognized claim does not establish that the agent concealed a change.

**Verified** means the observation supports the scoped statement. **Contradicted** means the evidence conflicts with it. **Unknown** covers incomplete, stale, or insufficient evidence. JSON findings with a null claim include requirements, review signals and independent observations. Use category and basis to distinguish them. Audit exits successfully when it produces a report. Automation should inspect the verdicts.

- A direct Bash `cargo test` hook records an attempt. Use the recorder for a trustworthy process exit code, standard libtest counts, and snapshot checks. No test output is retained.
- Passing some tests never establishes that every test passed. Arguments are redacted, so the dashboard cannot reconstruct the exact filter. A later run cannot retroactively substantiate an earlier test claim.
- File findings describe the current net difference from the baseline. Anyone editing the worktree can affect it. Dependency findings cover standard Cargo and npm manifest tables. Lockfile contents and transitive versions are outside this initial scope.

### Keyboard controls

| Key | Action |
| --- | --- |
| ↑ / ↓ or k / j | Move selection |
| Enter / Esc | Open ledger or live evidence / go back |
| Click / right-click | Open a prompt / return to history |
| r / l | Refresh history / toggle live audit |
| PgUp / PgDn | Scroll evidence |
| 1–6 / Tab | Select a ledger view / cycle views |
| Tab in live audit | Switch between findings and newest-first timeline |
| v / c | Cycle live verdict / category filters |
| q or Ctrl+C | Exit |

## Architecture and trade-offs

1. [Repository inspection](../src/repo.rs) uses Git to enumerate tracked and non-ignored untracked paths. SHA-256 fingerprints include file type and Unix executable status. Existing staged, unstaged, and untracked contents become the baseline. Changes to staging alone are invisible. Two matching scans reduce races. A mismatch stops that audit and the TUI retries. This costs two full reads per refresh and cannot detect transient edits that are reverted between observations. Changes to ignore rules can change visibility. Submodule internals and non-UTF-8 paths are unsupported.
2. [Hooks](../src/hooks.rs) normalize lifecycle and tool metadata into [domain events](../src/model.rs). SessionStart captures a new baseline, with same-session compaction preserving it. Only one session per Git worktree is active. Late events from another session are rejected. Installing both integrations lets you switch agents between sessions.
3. [Session storage](../src/session.rs) uses a JSON file per session under the directory returned by `git rev-parse --absolute-git-dir`, in the `groundtruth` subdirectory. A file lock serializes writers and a rename publishes each revision. This keeps the first version inspectable and avoids a database. Each update rewrites the session. Large histories will need indexing or incremental persistence. Live audit uses the latest session. The prompt browser reads historical transcripts and saved findings separately.
4. [Extraction](../src/claims.rs) is deterministic. [Rules](../src/rules.rs) consume a read-only context and append findings. Add a function to the rule list and exercise it in [workflow tests](../tests/workflow.rs). Test freshness compares the entire visible tree before, after, and now. Even documentation or a newly generated Cargo.lock can invalidate evidence. Ignored files, environment changes, external inputs, and forged harness output remain outside this model.
5. The [UI event loop](../src/ui/mod.rs) receives reports over a bounded channel from a worker that waits two seconds between inspections. [State](../src/ui/state.rs) handles keys and selection. [Rendering](../src/ui/render.rs) only paints the current report. The CLI uses the same audit engine.

Session records include paths, fingerprints, dependency names and value hashes, agent session IDs, tool names, recognized claims, timestamps, and command metadata. Prompt hooks retain selected requirement excerpts. Saved observations can include source paths, declaration names, expected literals and limited stdout. Groundtruth does not copy full agent transcripts. Records remain local until removed. Optional planning sends unresolved text only when requested. Treat them as private. Anyone with write access to this directory can alter evidence.

Full source diffs, symbol and caller analysis, and comprehensive compiler policy checks remain outside this slice.

## Development

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Workflow tests use disposable Git repositories, real Cargo test processes, and synthetic Codex and Claude Code hook inputs. Dashboard and mouse tests use Ratatui’s in-memory backend.
