"""Trusted external oracle. This stage contains only the running executable."""
from pathlib import Path
import subprocess
import time

def tmux(*args):
    return subprocess.check_output(["tmux", "-L", "probe", "-f", "/dev/null", *args], text=True)

def wait_for(*labels):
    for _ in range(60):
        screen = tmux("capture-pane", "-p")
        if all(label in screen for label in labels):
            return
        time.sleep(.03)
    raise RuntimeError((labels, screen))

def launch():
    tmux("new-session", "-d", "-x", "90", "-y", "28", "/work/app")
    wait_for("PROJECTS  ·  2", "▄▀▀▀▀ █▀▀▀▄", "/tmp/alpha", "/tmp/beta")

Path("/tmp/home").mkdir()
for name in ("alpha", "beta"):
    root = Path("/tmp") / name
    subprocess.run(["git", "init", "-q", root], check=True)
    (root / "sentinel").write_text(name)
    subprocess.run(["/work/app", "init", "--manual"], cwd=root, check=True, stdout=subprocess.DEVNULL)

launch()
print("Logo and project selector rendered at 90×28")
tmux("send-keys", "j", "Enter")
wait_for("/  beta", "Live")
print("j + Enter opened beta")
tmux("send-keys", "q")
for _ in range(40):
    if subprocess.run(["tmux", "-L", "probe", "has-session"], stderr=subprocess.DEVNULL).returncode:
        break
    time.sleep(.03)
launch()
print("Both registrations survived restart")
tmux("send-keys", "d")
wait_for("REMOVE PROJECT")
tmux("send-keys", "y")
wait_for("PROJECTS  ·  1", "/tmp/beta")
repo = Path("/tmp/alpha")
assert (repo / "sentinel").read_text() == "alpha" and (repo / ".git").is_dir()
print("Removed alpha registration, sentinel and .git intact")
tmux("kill-server")
