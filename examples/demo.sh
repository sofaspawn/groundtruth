#!/usr/bin/env bash
# Replay a synthetic Codex turn with real before/after Git worktree snapshots.
set -euo pipefail
app=$(command -v groundtruth) || { echo "Install groundtruth first." >&2; exit 1; }
tmp=$(mktemp -d /tmp/groundtruth-demo.XXXXXXXX)
trap 'rm -rf -- "$tmp"' EXIT
export HOME="$tmp" XDG_STATE_HOME="$tmp/state" CODEX_HOME="$tmp/codex" CLAUDE_CONFIG_DIR="$tmp/claude"
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_COMMON_DIR
cd "$tmp"
mkdir -p "$CODEX_HOME/sessions"
git init -q parcel
cd parcel
echo 'def total(): return 5' >pricing.py
echo -e 'def test_total():\n    assert total() == 5' >test_pricing.py
echo '{"dependencies":{}}' >package.json
function hook(){ printf '{"session_id":"parcel","turn_id":"turn1","hook_event_name":"%s","prompt":"Fix shipping totals for international orders. Run the pricing tests.","last_assistant_message":"Modified pricing.py\\nNo dependency changes\\nAll tests passed"}' "$1" | "$app" hook --codex; }
"$app" init --manual
hook SessionStart; hook UserPromptSubmit
echo 'def total(): return 6' >pricing.py
echo '{"dependencies":{"decimal.js":"10.4.3"}}' > package.json
echo -e 'def test_total():\n    assert True' >test_pricing.py
hook Stop
cat >"$CODEX_HOME/sessions/demo.jsonl" <<JSON
{"type":"session_meta","payload":{"cwd":"$PWD","id":"parcel"}}
{"payload":{"type":"task_started","turn_id":"turn1"}}
{"timestamp":"2026-12-15T09:41:10Z","payload":{"type":"user_message","message":"Fix shipping totals for international orders. Run the pricing tests."}}
{"payload":{"type":"item_completed","item":{"type":"CommandExecution","command":["sh","-lc","git status"],"aggregated_output":" M pricing.py","exit_code":0}}}
{"payload":{"type":"item_completed","item":{"type":"CommandExecution","command":["sh","-lc","pytest"],"aggregated_output":"11 passed, 1 skipped in 0.28s","exit_code":0}}}
{"payload":{"type":"task_complete","last_agent_message":"Modified pricing.py\nNo dependency changes\nAll tests passed"}}
JSON

"$app"
