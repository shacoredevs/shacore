#!/usr/bin/env bash
# Starts the three hotel services on this computer. Stop with Ctrl+C.
# Usage: ./run-all.sh
#
# Each service must be started from ITS OWN folder, because it reads
# `config/*.toml` and `data/` relative to where it runs.
set -eu
cd "$(dirname "$0")"

# One secret shared by all services (they must agree so a token made by
# `guests` is accepted by `rooms` and `bookings`). For this demo we make a
# fresh random one each run; real deployments load it from a secret store.
export SHACORE_JWT_SECRET="${SHACORE_JWT_SECRET:-$(head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n')}"
export SHACORE_ENV="${SHACORE_ENV:-development}"
# Where `bookings` finds `rooms`.
export SHACORE_SERVICE_ROOMS_URL="http://127.0.0.1:8201"

cargo build --quiet
BIN="${CARGO_TARGET_DIR:-target}/debug"

pids=()
trap 'kill "${pids[@]}" 2>/dev/null || true' EXIT INT TERM

# A relative BIN would break after `cd`, so make it absolute.
case "$BIN" in /*) ;; *) BIN="$PWD/$BIN" ;; esac
# Run one service from its own folder, in the background.
start() { (cd "services/$1" && SHACORE_BIND_ADDR="127.0.0.1:$2" exec "$BIN/$1") & pids+=($!); }

start rooms 8201
start guests 8202
start bookings 8203
echo "rooms :8201   guests :8202   bookings :8203   (Ctrl+C to stop)"
wait
