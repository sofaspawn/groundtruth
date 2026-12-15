# Verifying a turn

Open a prompt with Enter. Start with **1 Claims**, **2 Review** and **5 Requests**. Select a row and use PgUp/PgDn to inspect the evidence, source, evaluated state and limitations. **6 Active** contains later investigations. A correct answer today cannot prove an earlier answer was correct.

## Try the runner

The first example requires no project or agent. Run the other examples inside a disposable Git repository with an app.py containing a single line, `print("hello")`.

```sh
groundtruth verify --demo
groundtruth verify --check 'python3 app.py prints "hello"'
groundtruth verify --check 'python3 app.py prints "goodbye"'
groundtruth verify --check 'File app.py contains "print"'
groundtruth verify --check 'File app.py exists'
groundtruth verify --check 'Run unittest test_app.py'
groundtruth verify --check 'Run Python tests'
```

The second and third commands generate opposite checks against the same script. The verifier compares stdout independently of the program, allowing one trailing newline. Nonzero exit, invalid UTF-8, missing source, timeout, cancellation and unavailable isolation leave a check unresolved. Source literals match within individual lines, including comments. A file lookup observes an entry in the Git-visible snapshot, which can include a symlink. A successful unittest check establishes only the process exit and reported summary. Test code can fake output. Groundtruth never treats that as proof of the user's behavioral requirement.

Use the same statement forms in a prompt. **a** proposes a check for the selection. **A** queues up to four eligible findings in the same provider and session, newest turns first. If the session ID is missing it stays within the selected turn. **D** runs the self-check. Review each command and confirm with **y**. **x** stops execution. Closing the ledger requests cancellation. Snapshot reads can finish before cancellation takes effect.

`groundtruth verify --last` explicitly authorizes up to four supported checks from the most recent local turn. It emits a JSON array, possibly empty. CLI verification reports verdicts in JSON. Inspect the verdict separately from process success. The existing `groundtruth run -- cargo test` recorder executes directly on the host and is for trusted projects only.

### Groundtruth's own UI

The built-in [welcome check](src/active/welcome.py) runs the current executable in tmux at 90×28 with a temporary home. It initializes two synthetic repositories, checks the rendered logo and project list, opens beta with j and Enter, quits, restarts and removes alpha. It verifies the sentinel file and Git directory remain. It does not prove all files survived or exercise agent installation. The result carries the tested executable's SHA-256. Compare the installed executable to a reference build on Linux with the following commands.

```sh
cargo build --release --locked
groundtruth verify --binary "$(sha256sum target/release/groundtruth | cut -d' ' -f1)"
```

Different build options can change the digest. A match establishes byte identity. Source provenance still depends on how the reference was built.

## Boundaries and persistence

- Active execution currently targets Linux with unprivileged user namespaces, Bubblewrap, util-linux prlimit, Python 3 and a merged /usr layout. The demo also needs Git, tmux and UTF-8 support. [Bubblewrap](https://github.com/containers/bubblewrap) supplies namespace primitives. The [runner](src/active/sandbox.rs) defines the policy. There is no fallback to executing project code on the host.
- The child receives system binaries, libraries and shared data read-only, a synthetic passwd entry, a fresh environment, a private network namespace, a 64 MiB temporary directory and a read-only stage. No host home, Git metadata or project directory is mounted. The script check stages only its named Python file. Discovery stages visible Python sources outside dot directories, up to 256 files, 1 MiB each and 8 MiB total. Those sources can themselves contain secrets. Review the project before allowing execution.
- Source staging checks regular files, link counts and digests and refuses symlink traversal. A changed post-check snapshot invalidates the result. Changes reverted between reads, ignored inputs and writers modifying local evidence remain outside this guarantee.
- Execution budgets are six seconds per Python probe and ten seconds for the self-check, five CPU seconds per process, 512 MiB per address space, 48 processes via RLIMIT_NPROC, 128 descriptors, 4 MiB per output file and 64 KiB per captured stream. These are process limits, not aggregate cgroup quotas. Git inspection and staging are separate from the subprocess deadline. There is no permission mode for destructive commands, elevated privileges or networked project execution.
- Attempts and results are stored below the Git data directory in `groundtruth/active`. The key hashes provider, session, turn, timestamp, prompt and reply. Manual checks use a separate directory. The ledger reads up to 32 recent results per key. A standalone demo or digest comparison prints its record directly. Logs and requirement excerpts are private, mutable local data. Inspect or remove them when appropriate.

## Optional inference

No provider runs automatically. **i** asks permission to send unresolved text to Ollama when `GROUNDTRUTH_OLLAMA_MODEL` names a locally installed model. Configure a trusted server with [cloud features disabled](https://docs.ollama.com/faq) using `OLLAMA_NO_CLOUD=1` and restart it. Groundtruth uses loopback and rejects cloud model names. It cannot enforce what an independently configured service does with requests.

```sh
groundtruth plan --last ollama MODEL
groundtruth plan --last openai MODEL --allow-network
groundtruth plan --last anthropic MODEL --allow-network
```

Use a model supporting structured output. Hosted calls require `OPENAI_API_KEY` or `ANTHROPIC_API_KEY`, respectively. [OpenAI's Codex authentication guide](https://developers.openai.com/codex/auth) directs general API use to Platform keys. [Anthropic's credential policy](https://code.claude.com/docs/en/legal-and-compliance) restricts consumer OAuth use. Groundtruth never reads subscription tokens. Running the CLI command authorizes sending unresolved prompt and reply excerpts. Those can contain private code, secrets or paths. No source files are automatically uploaded.

The [client](src/inference/http.rs) uses /usr/bin/curl with fixed endpoints and supplies headers and request data on stdin. It requests [OpenAI structured outputs](https://developers.openai.com/api/docs/guides/structured-outputs), [Anthropic JSON schema output](https://platform.claude.com/docs/en/build-with-claude/structured-outputs) or [Ollama structured output](https://docs.ollama.com/capabilities/structured-outputs). Each invocation allows one request, 8 KiB of combined excerpts, 1,200 requested output tokens, 30 seconds and up to 12 proposals. The interface shows reported token usage. It does not estimate provider billing. A dispatched planning request can finish after the ledger closes.

The provider can only propose a quoted assertion, origin, kind, evidence gap and enumerated strategy. The verifier rejects invented quotes, extra fields and malformed responses. A quote can still be misleading. Inferred criteria remain advisory. Subjective proposals are excluded. **6 Active** shows proposed checks with Unknown verdicts. Review a proposal and press **a** to start a separate approval. There is no automatic retry or autonomous command loop.

## Extending and evaluating

[Markdown filtering](src/markdown.rs), [requirements](src/intent.rs) and [passive rules](src/rules.rs) are independent of rendering. Extraction is heuristic, with limited paraphrase handling. Prompt capture retains up to 32 short explicit requirements. Mention checks can miss paraphrases. Rust public signatures use lexical hashes and TypeScript checks cover selected explicit booleans in valid JSON. These signals cannot establish caller impact. Add a new behavioral oracle in [Probe](src/active/probe.rs) with its own typed inputs, evidence scope and negative tests. Keep model text out of command construction.

```sh
cargo test --locked
cargo test --locked evaluate_ledger_corpus -- --nocapture
cargo test --locked -- --ignored
cargo build --locked
python3 tests/terminal.py target/debug/groundtruth
```

The [small labeled corpus](tests/fixtures/ledger.json) measures extracted titles against expected titles, incorrect verdicts and decisive coverage among expected claims. Elapsed time includes CLI startup and local transcript loading. Inference spend is zero by construction for this deterministic fixture. It is a regression gate, not a representative benchmark. The ignored tests require Linux isolation. The external terminal regression uses synthetic local Codex history, cancels one action, verifies a contradictory result, checks resize and verifies the working file survived.
