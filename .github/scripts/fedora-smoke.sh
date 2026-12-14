#!/bin/sh
set -eu

runtime_dir=$(mktemp -d)
export XDG_RUNTIME_DIR="$runtime_dir"
export GDK_BACKEND=x11

app_pid=
cleanup() {
  if [ -n "$app_pid" ]; then kill "$app_pid" 2>/dev/null || true; fi
  rm -rf "$runtime_dir"
}
trap cleanup EXIT INT TERM

src-gpui/target/debug/graphite > "$runtime_dir/graphite.log" 2>&1 &
app_pid=$!
ready=0
for attempt in $(seq 1 60); do
  if cli/target/debug/graphite-cli --no-launch diagnostics > "$runtime_dir/status.log" 2>&1; then ready=1; break; fi
  if ! kill -0 "$app_pid" 2>/dev/null; then break; fi
  sleep 1
done
if [ "$ready" -ne 1 ]; then cat "$runtime_dir/graphite.log" "$runtime_dir/status.log"; exit 1; fi
cli/target/debug/graphite-cli --no-launch status
