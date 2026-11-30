#!/usr/bin/env bash
set -euo pipefail

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
root=$(mktemp -d -t ghost-tasks.XXXXXX)
name=tasks-${root##*.}
compositor=/tmp/gs-sbx-$name
pid=
cleanup() {
    if [[ -n $pid ]]; then
        kill "$pid" 2>/dev/null || true
        for _ in $(seq 50); do
            kill -0 "$pid" 2>/dev/null || break
            sleep 0.1
        done
        if kill -0 "$pid" 2>/dev/null; then
            echo "smoke-tasks: compositor $pid did not stop; $compositor left for inspection" >&2
        else
            rm -rf -- "$compositor"
        fi
    fi
    rm -rf -- "$root"
}
trap cleanup EXIT
mkdir -m 700 "$root/state"
mkdir -p "$root/data/applications"
cat > "$root/data/applications/afk-match.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Task matching fixture
Exec=true
Icon=application-x-executable
StartupWMClass=afk-original
EOF
cp "$repo/scripts/smoke-tasks.qml" "$root/shell.qml"
cp -r "$repo/widgets/tasks" "$root/tasks"
cp -r "$repo/shell/kit" "$root/kit"
started=$(bash "$repo/scripts/headless-kwin.sh" "$name")
pid=$(sed -n 's/^pid=//p' <<< "$started")
env -i HOME="$root" PATH="$PATH" WAYLAND_DISPLAY="$compositor/run/ghost-sbx-$name" \
    DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent XDG_RUNTIME_DIR="$compositor/run" \
    XDG_STATE_HOME="$root/state" XDG_DATA_HOME="$root/data" XDG_DATA_DIRS="$root/data" GHOST_SOCKET="$root/ghostd.sock" QML_IMPORT_PATH="$root/kit" \
    NO_COLOR=1 QT_QPA_PLATFORM=wayland timeout 20 qs -p "$root/shell.qml" > "$root/log" 2>&1 || {
    cat "$root/log"
    exit 1
}
for marker in 'animated title click' 'stable app order' 'popup consumers' 'pin drag'; do
    grep -F "tasks: PASS $marker" "$root/log" || { cat "$root/log"; exit 1; }
done
if grep -E 'ReferenceError|TypeError|Binding loop|Cannot assign|tasks: FAIL' "$root/log"; then
    exit 1
fi
