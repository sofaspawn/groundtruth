# Groundtruth

Groundtruth checks what **Codex and Claude Code** say they did against Git changes and recorded test runs. Pick a prompt in the terminal to see which claims are **verified**, **contradicted** or **unknown**.

It runs locally. No account or API key required.

![Groundtruth contradicts “Dependencies unchanged” and shows that decimal.js was added to package.json](docs/screenshots/ledger.png)

## Try it without an agent

You’ll need Git, Bash and [stable Rust with Cargo](https://rustup.rs/). Run these commands in a terminal.

```sh
git clone https://github.com/sofaspawn/groundtruth.git
cd groundtruth
cargo install --locked --path .
export PATH="$HOME/.cargo/bin:$PATH"
bash examples/demo.sh
```

1. Press **Enter** on `parcel`, then **Enter** on the prompt.
2. In **Claims**, inspect the dependency the agent said it hadn’t added.
3. Press **2** for **Review**. A test that compared two values now says `assert True`.

The demo replays a synthetic Codex session. Press **q** to quit and delete the temporary project.

![Review flags a weakened assertion on line 2 of test_pricing.py and two files missing from the agent’s reply](docs/screenshots/review.png)

## Use your own repository

From a Git worktree, run `groundtruth`. Press **a** to add the directory, then **Tab** to complete its path. Choose **Manual** to browse existing local history without installing hooks.

For live monitoring, choose **Codex**, **Claude Code** or **Both** during setup. Approve the project hooks, review them with `/hooks` in your agent, then start a fresh session in another terminal.

| Key | Action |
| --- | --- |
| **l** | Watch changes and test results live |
| **r** | Refresh prompt history |
| **5** | Compare the original request with the evidence |
| **a** in a ledger | Review a proposed check before running it |

[Setup, CLI and development](docs/guide.md) · [Active checks, isolation and optional inference](VERIFICATION.md)
