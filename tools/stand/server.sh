#!/usr/bin/env bash
# The local stand for browser checks (docs/041): a release build of the server with its
# own database in ~/.cache/crm-stand, on 127.0.0.1:8090, without abuzhuma.
#   server.sh start [static dir]   build if needed, start, wait until it answers
#   server.sh stop                 stop the server started here
#   server.sh reset                stop and delete the stand database and its files
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
DIR=${CRM_STAND_DIR:-$HOME/.cache/crm-stand}
PORT=${CRM_STAND_PORT:-8090}
BASE="http://127.0.0.1:$PORT"
mkdir -p "$DIR"

stop() {
  if [ -f "$DIR/server.pid" ]; then
    kill "$(cat "$DIR/server.pid")" 2>/dev/null || true
    rm -f "$DIR/server.pid"
  fi
}

case "${1:-}" in
  start)
    stop
    cd "$ROOT"
    cargo build -q --release -p server
    DATABASE_PATH="$DIR/crm.db" PUBLIC_URL="$BASE" CLIENT_SECRET=local DEV=1 \
      BIND="127.0.0.1:$PORT" STATIC_DIR="${2:-web}" PACKAGES_DIR=packages RUST_LOG=info \
      nohup ./target/release/server >"$DIR/server.log" 2>&1 &
    echo $! >"$DIR/server.pid"
    for _ in $(seq 1 100); do
      if curl -s -o /dev/null "$BASE/healthz"; then
        echo "stand: $BASE (pid $(cat "$DIR/server.pid"), log $DIR/server.log)"
        exit 0
      fi
      sleep 0.2
    done
    echo "stand: no answer, see $DIR/server.log" >&2
    tail -n 20 "$DIR/server.log" >&2
    exit 1
    ;;
  stop)
    stop
    echo "stand: stopped"
    ;;
  reset)
    stop
    rm -rf "$DIR"
    echo "stand: removed $DIR"
    ;;
  *)
    echo "usage: $0 start [static dir] | stop | reset" >&2
    exit 2
    ;;
esac
