#!/bin/sh
# Run with absolute paths to tambo and the reviewed st executable.
set -eu
umask 077
tambo=${1:?expected tambo path}
st=${2:?expected st path}
sandbox=$(mktemp -d)
trap 'rm -rf "$sandbox"' EXIT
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
    attach-session) [ "$4" = -t ] && [ "$5" = demo-pane ] ;;
    *) exit 1 ;;
esac
EOF
chmod +x "$sandbox/bin/tmux"
printf '%s\n' '{"name":"demo","pane":"demo-pane","role":"worker"}' > "$store/crew/demo.json"
fresh() {
    env -i HOME="$sandbox" PATH="$sandbox/bin" "$@"
}
fresh st --version | grep '^st 0\.4\.0 '
if fresh st --root "$store" attach --no-start demo; then
    echo 'Unexpected attach without a socket' >&2
    exit 1
fi
fresh "$tambo" crew-socket --shanty-root "$store" --tmux-socket example-pool
# Keep only calls made by the second shell.
: > "$sandbox/log"
fresh st --root "$store" attach --no-start demo
grep -Fx -- '<-L><example-pool><attach-session><-t><demo-pane>' "$sandbox/log"
