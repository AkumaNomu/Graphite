#!/bin/sh
set -eu

runtime_dir=$(mktemp -d)
export XDG_RUNTIME_DIR="$runtime_dir"
export WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1
export GDK_BACKEND=x11

vite_pid=
app_pid=
cleanup() {
  if [ -n "$app_pid" ]; then kill "$app_pid" 2>/dev/null || true; fi
  if [ -n "$vite_pid" ]; then kill "$vite_pid" 2>/dev/null || true; fi
  rm -rf "$runtime_dir"
}
trap cleanup EXIT INT TERM

pnpm dev > "$runtime_dir/vite.log" 2>&1 &
vite_pid=$!
ready=0
for attempt in $(seq 1 60); do
  if curl -fsS http://127.0.0.1:1420/ > /dev/null; then ready=1; break; fi
  if ! kill -0 "$vite_pid" 2>/dev/null; then break; fi
  sleep 1
done
if [ "$ready" -ne 1 ]; then cat "$runtime_dir/vite.log"; exit 1; fi

src-tauri/target/debug/graphite > "$runtime_dir/graphite.log" 2>&1 &
app_pid=$!
ready=0
for attempt in $(seq 1 60); do
  if cli/target/debug/graphite-cli --no-launch status > "$runtime_dir/status.log" 2>&1; then ready=1; break; fi
  if ! kill -0 "$app_pid" 2>/dev/null; then break; fi
  sleep 1
done
if [ "$ready" -ne 1 ]; then cat "$runtime_dir/graphite.log" "$runtime_dir/status.log"; exit 1; fi
cat "$runtime_dir/status.log"
cli/target/debug/graphite-cli --no-launch diagnostics > /dev/null
