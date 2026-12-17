#!/usr/bin/env bash
# Walks through the whole hotel flow. Start the services first (./run-all.sh).
# Usage: scripts/smoke.sh
set -u
ROOMS=http://127.0.0.1:8201 GUESTS=http://127.0.0.1:8202 BOOKINGS=http://127.0.0.1:8203
fail=0
check() { if [ "$2" = "$3" ]; then echo "ok   $1 ($3)"; else echo "FAIL $1: expected $2, got $3"; fail=1; fi; }
code() { curl -s -o /dev/null -w '%{http_code}' "$@"; }
J='content-type: application/json'
token() { curl -s -H "$J" -d "{\"email\":\"$1\",\"password\":\"$2\"}" $GUESTS/login | sed -E 's/.*"access_token":"([^"]+)".*/\1/'; }
EMAIL="smoke$RANDOM@example.com"

echo "--- rooms (public browsing)"
check "list rooms is public"            200 "$(code $ROOMS/rooms)"
check "one room is public"              200 "$(code $ROOMS/rooms/1)"
check "unknown room"                    404 "$(code $ROOMS/rooms/9999)"
check "creating a room needs login"     401 "$(code -H "$J" -d '{}' $ROOMS/rooms)"

echo "--- guests"
check "register"                        201 "$(code -H "$J" -d "{\"email\":\"$EMAIL\",\"name\":\"Smoke\",\"password\":\"correct horse\"}" $GUESTS/register)"
check "same email again"                409 "$(code -H "$J" -d "{\"email\":\"$EMAIL\",\"name\":\"Smoke\",\"password\":\"correct horse\"}" $GUESTS/register)"
check "weak password"                   400 "$(code -H "$J" -d '{"email":"x@example.com","name":"X","password":"short"}' $GUESTS/register)"
check "wrong password"                  401 "$(code -H "$J" -d "{\"email\":\"$EMAIL\",\"password\":\"nope nope nope\"}" $GUESTS/login)"
check "unknown email"                   401 "$(code -H "$J" -d '{"email":"ghost@example.com","password":"whatever1"}' $GUESTS/login)"
G=$(token "$EMAIL" "correct horse")
S=$(token staff@example-hotel.com ChangeMe-Staff-1)
check "me without token"                401 "$(code $GUESTS/me)"
check "me with guest token"             200 "$(code -H "Authorization: Bearer $G" $GUESTS/me)"
check "tampered token"                  401 "$(code -H "Authorization: Bearer ${G}x" $GUESTS/me)"
check "guest list as guest"             403 "$(code -H "Authorization: Bearer $G" $GUESTS/guests)"
check "guest list as staff"             200 "$(code -H "Authorization: Bearer $S" $GUESTS/guests)"
if curl -s -H "Authorization: Bearer $S" $GUESTS/guests | grep -q "password"; then echo "FAIL password data leaked"; fail=1; else echo "ok   no password data in output"; fi

echo "--- rooms (staff)"
check "add room as guest"               403 "$(code -H "Authorization: Bearer $G" -H "$J" -d '{"number":"999","kind":"single","price_cents":5000,"capacity":1}' $ROOMS/rooms)"
check "add room as staff"               201 "$(code -H "Authorization: Bearer $S" -H "$J" -d '{"number":"999","kind":"single","price_cents":5000,"capacity":1}' $ROOMS/rooms)"
check "invalid room"                    400 "$(code -H "Authorization: Bearer $S" -H "$J" -d '{"number":"","kind":"castle","price_cents":0,"capacity":0}' $ROOMS/rooms)"

echo "--- bookings"
B="Authorization: Bearer $G"
check "bookings need login"             401 "$(code $BOOKINGS/bookings)"
OUT=$(curl -s -H "$B" -H "$J" -d '{"room_id":2,"check_in":"2032-06-10","check_out":"2032-06-13"}' $BOOKINGS/bookings)
echo "$OUT" | grep -q '"status":"confirmed"' && echo "ok   booking created: $OUT" || { echo "FAIL create: $OUT"; fail=1; }
ID=$(echo "$OUT" | sed -E 's/.*"id":([0-9]+).*/\1/')
check "overlapping dates"               400 "$(code -H "$B" -H "$J" -d '{"room_id":2,"check_in":"2032-06-12","check_out":"2032-06-14"}' $BOOKINGS/bookings)" || true
check "unknown room"                    404 "$(code -H "$B" -H "$J" -d '{"room_id":9999,"check_in":"2032-06-10","check_out":"2032-06-11"}' $BOOKINGS/bookings)"
check "past date"                       400 "$(code -H "$B" -H "$J" -d '{"room_id":2,"check_in":"2001-01-01","check_out":"2001-01-02"}' $BOOKINGS/bookings)"
check "get own booking"                 200 "$(code -H "$B" $BOOKINGS/bookings/$ID)"
check "seed booking belongs to Ada"     404 "$(code -H "$B" $BOOKINGS/bookings/1)"
check "staff sees any booking"          200 "$(code -H "Authorization: Bearer $S" $BOOKINGS/bookings/1)"
check "cancel own booking"              200 "$(code -X DELETE -H "$B" $BOOKINGS/bookings/$ID)"
check "dates free again after cancel"   201 "$(code -H "$B" -H "$J" -d '{"room_id":2,"check_in":"2032-06-10","check_out":"2032-06-13"}' $BOOKINGS/bookings)"
[ $fail = 0 ] && echo "ALL OK" || { echo "SOME CHECKS FAILED"; exit 1; }
