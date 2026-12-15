"""Optional real-terminal regression. Pass a path to a built Groundtruth."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

binary = Path(sys.argv[1]).resolve()
with tempfile.TemporaryDirectory() as temp:
    root = Path(temp) / "repo"
    env = dict(PATH="/usr/bin", HOME=temp, LANG="C.UTF-8", SHELL="/bin/sh")
    subprocess.run(["git", "init", "-q", root], check=True, env=env)
    (root / "app.py").write_text("print('wrong')")
    subprocess.run([binary, "init", "--manual"], cwd=root, check=True, env=env)
    logs = Path(temp) / ".codex/sessions"
    logs.mkdir(parents=True)
    entries = [
        dict(type="session_meta", payload=dict(cwd=str(root), id="fixture")),
        dict(payload=dict(type="user_message", message='python3 app.py prints "hello"')),
        dict(payload=dict(type="task_complete", last_agent_message="Tests passed.")),
    ]
    (logs / "fixture.jsonl").write_text("".join(json.dumps(e) + "\n" for e in entries))

    def tmux(*args):
        return subprocess.check_output(
            ["tmux", "-S", temp + "/tmux", "-f", "/dev/null", *args],
            cwd=root, env=env, text=True,
        )

    def screen(label):
        for _ in range(80):
            pane = tmux("capture-pane", "-p")
            if label in pane:
                return
            time.sleep(.05)
        raise AssertionError((label, pane))

    tmux("new-session", "-d", "-x", "104", "-y", "28", str(binary))
    try:
        screen("PROJECTS")
        tmux("send-keys", "Enter")
        screen("Claim ledgers")
        tmux("send-keys", "Enter", "5")
        screen("explicit requirement")
        tmux("send-keys", "a")
        screen("Confirm checks")
        tmux("send-keys", "Escape")
        screen("Cancelled")
        assert not (root / ".git/groundtruth/active").exists()
        tmux("send-keys", "a", "y")
        screen("Completed")
        screen("Contradicted")
        screen("wrong")
        tmux("resize-window", "-x", "44", "-y", "15")
        screen("6 Act")
        tmux("send-keys", "m", "m", "v")
        screen("All active")
        assert (root / "app.py").read_text() == "print('wrong')"
    finally:
        tmux("kill-server")
