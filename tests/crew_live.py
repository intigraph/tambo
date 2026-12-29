"""Run only under the isolated crew_live_clean_shell fixture."""
import json
import os
from pathlib import Path
import pty
import select
import subprocess

home = Path.home()
sockets = Path(os.environ["TMUX_TMPDIR"])
if not sockets.is_absolute() or any(sockets.iterdir()):
    raise RuntimeError("expected an empty private socket directory")
store = home / ".shanty"
assert (home / ".config/shantytown/root").read_text().strip() == str(store)
cards = store / "crew"
cards.mkdir(exist_ok=True)
(cards / "demo.json").write_text(json.dumps(dict(name="demo", role="worker", pane="st-demo", harness="codex")))


def output(*args, cwd=None):
    return subprocess.check_output(args, cwd=cwd, text=True, timeout=10).strip()


def tmux(*args):
    return output("tmux", "-L", "shanty", *args)


def pane():
    return tmux("display-message", "-p", "-t", "st-demo", "#{session_id} #{pane_id} #{pane_pid}")


marker = json.loads(output("sd", "create", "fresh shell marker", "--json", cwd=store))
assert json.loads(output("st", "work", "item", "show", marker["id"]))["title"] == marker["title"]
tmux("-f", "/dev/null", "new-session", "-d", "-s", "st-demo", "sleep 60")
try:
    before = pane()
    pid, fd = pty.fork()
    if not pid:
        os.execvp("st", ["st", "attach", "--no-start", "-r", "demo"])
    try:
        assert select.select([fd], [], [], 10)[0]
        data = os.read(fd, 4096)
        assert tmux("list-clients", "-F", "#{client_session} #{client_readonly}") == "st-demo 1", data
    finally:
        tmux("detach-client", "-s", "st-demo")
        os.close(fd)
        os.waitpid(pid, 0)
    assert pane() == before
    print("verified", marker["id"], before)
finally:
    tmux("kill-server")
