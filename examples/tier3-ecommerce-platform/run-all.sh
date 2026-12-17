#!/usr/bin/env bash
# Starts all five shop services on this computer. Stop with Ctrl+C.
# Usage: ./run-all.sh
#
# Each service must be started from ITS OWN folder, because it reads
# `config/*.toml`, `data/` and `uploads/` relative to where it runs.
set -eu
cd "$(dirname "$0")"

# Two secrets, made fresh at random for this demo run. Real deployments load
# them from a secret store (never from files in git).
rand() { head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n'; }
# All services must share the JWT secret, so a token made by `accounts` is
# accepted everywhere.
export SHACORE_JWT_SECRET="${SHACORE_JWT_SECRET:-$(rand)}"
# Only the gateway needs the CSRF secret.
export SHACORE_CSRF_SECRET="${SHACORE_CSRF_SECRET:-$(rand)}"
export SHACORE_ENV="${SHACORE_ENV:-development}"
# We use plain http on localhost, so the cookies cannot be marked `Secure`.
# NEVER set this in production.
export SHACORE_CSRF_INSECURE_COOKIE=1
# Where each service lives.
export SHACORE_SERVICE_ACCOUNTS_URL="http://127.0.0.1:8301"
export SHACORE_SERVICE_CATALOG_URL="http://127.0.0.1:8302"
export SHACORE_SERVICE_ORDERS_URL="http://127.0.0.1:8303"
export SHACORE_SERVICE_DASHBOARD_URL="http://127.0.0.1:8304"
# Optional: export REDIS_URL=redis://127.0.0.1:6379 before running to use Redis.

cargo build --quiet
BIN="${CARGO_TARGET_DIR:-target}/debug"
case "$BIN" in /*) ;; *) BIN="$PWD/$BIN" ;; esac

pids=()
trap 'kill "${pids[@]}" 2>/dev/null || true' EXIT INT TERM

# start <folder under services/> <binary name> <port>
start() { (cd "services/$1" && SHACORE_BIND_ADDR="127.0.0.1:$3" exec "$BIN/$2") & pids+=($!); }

start identity/accounts     accounts  8301
start commerce/catalog      catalog   8302
start commerce/orders       orders    8303
start backoffice/dashboard  dashboard 8304
sleep 1
start gateway               gateway   8300
echo "gateway :8300 (the public door)   accounts :8301  catalog :8302  orders :8303  dashboard :8304"
echo "Try:  curl http://127.0.0.1:8300/products      (Ctrl+C to stop)"
wait
