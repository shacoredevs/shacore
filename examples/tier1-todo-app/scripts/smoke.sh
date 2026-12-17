#!/usr/bin/env bash
# Exercises every route of the todo app. Usage: scripts/smoke.sh [base_url]
# The app must be running with TODO_API_KEY set to the same value as $KEY.
set -u
BASE="${1:-http://127.0.0.1:8080}"
KEY="${TODO_API_KEY:?export TODO_API_KEY first}"
fail=0
check() { # check "<what>" <expected_status> <actual_status>
  if [ "$2" = "$3" ]; then echo "ok   $1 ($3)"; else echo "FAIL $1: expected $2, got $3"; fail=1; fi
}
code() { curl -s -o /dev/null -w '%{http_code}' "$@"; }
J='content-type: application/json'
H="X-API-Key: $KEY"

check "public /about needs no key"        200 "$(code $BASE/about)"
check "private /todos without key"        401 "$(code $BASE/todos)"
check "private /todos with wrong key"     401 "$(code -H 'X-API-Key: nope' $BASE/todos)"
check "list todos with key"               200 "$(code -H "$H" $BASE/todos)"
check "filter ?done=true"                 200 "$(code -H "$H" "$BASE/todos?done=true")"
check "create todo"                       201 "$(code -H "$H" -H "$J" -d '{"title":"  smoke test  "}' $BASE/todos)"
check "empty title is rejected"           400 "$(code -H "$H" -H "$J" -d '{"title":"   "}' $BASE/todos)"
check "malformed JSON is rejected"        400 "$(code -H "$H" -H "$J" -d '{oops' $BASE/todos)"
check "unknown todo is 404"               404 "$(code -H "$H" $BASE/todos/99999)"
check "update todo 2"                     200 "$(code -X PATCH -H "$H" -H "$J" -d '{"done":true}' $BASE/todos/2)"
check "oversized body is rejected"        413 "$(head -c 200000 /dev/zero | tr '\0' 'a' | code -H "$H" -H "$J" --data-binary @- $BASE/todos)"
NEW=$(curl -s -H "$H" -H "$J" -d '{"title":"to delete"}' $BASE/todos | sed -E 's/.*"id":([0-9]+).*/\1/')
check "delete todo $NEW"                  204 "$(code -X DELETE -H "$H" $BASE/todos/$NEW)"
check "deleted todo is gone"              404 "$(code -H "$H" $BASE/todos/$NEW)"
[ $fail = 0 ] && echo "ALL OK" || { echo "SOME CHECKS FAILED"; exit 1; }
