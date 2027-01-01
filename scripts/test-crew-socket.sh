#!/bin/sh
# Run with absolute paths to tambo and the reviewed st executable.
set -eu
umask 077
tambo=${1:?expected tambo path}
st=${2:?expected st path}
sandbox=$(mktemp -d)
trap 'rm -rf "$sandbox"' EXIT
# The store refuses symlinked parents, such as /var on macOS.
sandbox=$(cd "$sandbox" && pwd -P)
store="$sandbox/example project/.shanty"
mkdir -p "$sandbox/bin" "$store/crew"
ln -s "$st" "$sandbox/bin/st"
cat >"$sandbox/bin/tmux" <<'EOF'
#!/bin/sh
# Delimit each argument so that joined or split arguments stay visible.
{ printf '<%s>' "$@"; echo; } >> "$HOME/log"
[ "$1" = -L ] && [ "$2" = example-pool ] || exit 1
case "$3" in
    list-sessions) echo demo-pane ;;
    list-panes) echo '%1 demo-pane' ;;
    attach-session) [ "$#" = 5 ] && [ "$4" = -t ] && [ "$5" = demo-pane ] ;;
    *) exit 1 ;;
esac
EOF
chmod +x "$sandbox/bin/tmux"
: > "$sandbox/log"
printf '%s\n' '{"name":"demo","pane":"demo-pane","role":"worker"}' > "$store/crew/demo.json"
fail() {
    echo "$*" >&2
    cat "$sandbox/log" >&2
    exit 1
}
fresh() {
    env -i HOME="$sandbox" PATH="$sandbox/bin" "$@"
}
fresh st --version | grep '^st 0\.4\.0 '
if fresh st --root "$store" attach --no-start demo; then
    fail 'Unexpected attach without a socket'
fi
# The fake refuses this call, but a real default server might accept it.
if grep -qF '<attach-session>' "$sandbox/log"; then
    fail 'Attach attempted before the socket was configured'
fi
fresh "$tambo" crew-socket --shanty-root "$store" --tmux-socket example-pool
# Keep only calls made by the second shell.
: > "$sandbox/log"
status=0
fresh st --root "$store" attach --no-start demo || status=$?
if grep -qv '^<-L><example-pool>' "$sandbox/log"; then
    fail 'Second shell used another tmux server'
fi
# Comparing every attach line also rejects extra arguments and repeats.
attached=$(grep -F '<attach-session>' "$sandbox/log" || :)
[ "$attached" = '<-L><example-pool><attach-session><-t><demo-pane>' ] ||
    fail 'Second shell did not attach exactly once to the intended pane'
[ "$status" = 0 ] || fail "Second shell attach exited with status $status"
echo "Attached once: $attached"
