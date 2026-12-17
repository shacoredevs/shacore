#!/usr/bin/env bash
# Exercises the whole shop THROUGH THE GATEWAY. Start the services first (./run-all.sh).
# Usage: scripts/smoke.sh
set -u
GW=http://127.0.0.1:8300
ACC=http://127.0.0.1:8301 CAT=http://127.0.0.1:8302
ORIGIN="http://localhost:3000"
fail=0
check() { if [ "$2" = "$3" ]; then echo "ok   $1 ($3)"; else echo "FAIL $1: expected $2, got $3"; fail=1; fi; }
code() { curl -s -o /dev/null -w '%{http_code}' "$@"; }
J='content-type: application/json'
field() { sed -E "s/.*\"$1\":\"?([^\",}]+)\"?.*/\1/"; }
login() { curl -s -H "$J" -d "{\"email\":\"$1\",\"password\":\"$2\"}" $GW/auth/login | field access_token; }
A() { echo "Authorization: Bearer $1"; }

echo "--- public and private"
check "products are public"              200 "$(code $GW/products)"
check "one product is public"            200 "$(code $GW/products/1)"
check "inactive product looks missing"   404 "$(code $GW/products/4)"
check "orders need login"                401 "$(code $GW/orders)"
check "users need login"                 401 "$(code $GW/users)"
check "dashboard needs login"            401 "$(code $GW/dashboard/summary)"
check "garbage token"                    401 "$(code -H "$(A not.a.token)" $GW/orders)"

echo "--- gateway allowlist"
check "unknown route"                    404 "$(code $GW/nope)"
check "internal path is not forwarded"   404 "$(code $GW/internal/products/summary)"
check "encoded dot-dot is refused"       404 "$(code --path-as-is "$GW/products/%2e%2e/internal/products/summary")"
check "plain dot-dot is refused"         404 "$(code --path-as-is "$GW/products/../internal/products/summary")"
check "prefix lookalike is not routed"   404 "$(code $GW/products-secret)"

echo "--- accounts"
EMAIL="smoke$RANDOM@example.com"; EMAIL2="smoke$RANDOM@example.com"
check "register"                         201 "$(code -H "$J" -d "{\"email\":\"$EMAIL\",\"name\":\"Smoke\",\"password\":\"correct horse\"}" $GW/auth/register)"
check "same email again"                 409 "$(code -H "$J" -d "{\"email\":\"$EMAIL\",\"name\":\"Smoke\",\"password\":\"correct horse\"}" $GW/auth/register)"
check "weak password"                    400 "$(code -H "$J" -d '{"email":"x@example.com","name":"X","password":"short"}' $GW/auth/register)"
check "wrong password"                   401 "$(code -H "$J" -d "{\"email\":\"$EMAIL\",\"password\":\"nope nope nope\"}" $GW/auth/login)"
check "unknown email"                    401 "$(code -H "$J" -d '{"email":"ghost@example.com","password":"whatever1"}' $GW/auth/login)"
check "register second customer"         201 "$(code -H "$J" -d "{\"email\":\"$EMAIL2\",\"name\":\"Other\",\"password\":\"correct horse\"}" $GW/auth/register)"
C=$(login "$EMAIL" "correct horse"); C2=$(login "$EMAIL2" "correct horse")
M=$(login manager@example-shop.com ChangeMe-Manager-1); AD=$(login admin@example-shop.com ChangeMe-Admin-1)
check "me as customer"                   200 "$(code -H "$(A $C)" $GW/auth/me)"
check "tampered token"                   401 "$(code -H "$(A ${C}x)" $GW/auth/me)"
check "user list as customer"            403 "$(code -H "$(A $C)" $GW/users)"
check "user list as manager"             200 "$(code -H "$(A $M)" $GW/users)"
if curl -s -H "$(A $M)" $GW/users | grep -qi "password"; then echo "FAIL password data leaked"; fail=1; else echo "ok   no password data in output"; fi
check "manager cannot change roles"      403 "$(code -X PATCH -H "$(A $M)" -H "$J" -d '{"role":"admin"}' $GW/users/3/role)"
check "admin cannot change own role"     400 "$(code -X PATCH -H "$(A $AD)" -H "$J" -d '{"role":"customer"}' $GW/users/1/role)"
check "admin: bad role value"            400 "$(code -X PATCH -H "$(A $AD)" -H "$J" -d '{"role":"root"}' $GW/users/3/role)"

echo "--- internal routes are closed to people"
check "internal via customer token"      403 "$(code -H "$(A $C)" $CAT/internal/products/summary)"
check "internal via admin token"         403 "$(code -H "$(A $AD)" $CAT/internal/products/summary)"
check "internal without token"           401 "$(code $CAT/internal/products/summary)"

echo "--- catalog"
check "customer cannot add product"      403 "$(code -H "$(A $C)" -H "$J" -d '{"sku":"TST-001","name":"T","price_cents":100,"stock":3}' $GW/products)"
SKU="TST-$RANDOM"
OUT=$(curl -s -H "$(A $M)" -H "$J" -d "{\"sku\":\"$SKU\",\"name\":\"Test item\",\"price_cents\":100,\"stock\":3}" $GW/products)
echo "$OUT" | grep -q "\"sku\":\"$SKU\"" && echo "ok   manager adds product" || { echo "FAIL add product: $OUT"; fail=1; }
PID=$(echo "$OUT" | field id)
check "duplicate sku"                    409 "$(code -H "$(A $M)" -H "$J" -d "{\"sku\":\"$SKU\",\"name\":\"Again\",\"price_cents\":100,\"stock\":3}" $GW/products)"
check "bad sku"                          400 "$(code -H "$(A $M)" -H "$J" -d '{"sku":"bad sku","name":"x","price_cents":1,"stock":1}' $GW/products)"
check "manager updates price"            200 "$(code -X PATCH -H "$(A $M)" -H "$J" -d '{"price_cents":150}' $GW/products/$PID)"
check "list reflects the change (cache cleared)" 150 "$(curl -s $GW/products | tr '}' '\n' | grep "\"sku\":\"$SKU\"" | field price_cents)"
PNG=$(mktemp); printf '\x89PNG\r\n\x1a\n0000' > $PNG
check "picture: customer refused"        403 "$(code -X PUT -H "$(A $C)" --data-binary @$PNG $GW/products/$PID/image)"
check "picture: PNG accepted"            200 "$(code -X PUT -H "$(A $M)" -H 'content-type: image/png' --data-binary @$PNG $GW/products/$PID/image)"
check "picture: download is public"      200 "$(code $GW/products/$PID/image)"
check "picture: content-type is image/png" "image/png" "$(curl -s -o /dev/null -w '%{content_type}' $GW/products/$PID/image)"
check "picture: SVG refused"             400 "$(echo '<svg onload=alert(1)>' | code -X PUT -H "$(A $M)" --data-binary @- $GW/products/$PID/image)"
check "picture: fake type refused"       400 "$(echo 'not a picture' | code -X PUT -H "$(A $M)" -H 'content-type: image/png' --data-binary @- $GW/products/$PID/image)"
check "manager cannot delete"            403 "$(code -X DELETE -H "$(A $M)" $GW/products/$PID)"
check "admin deletes"                    204 "$(code -X DELETE -H "$(A $AD)" $GW/products/$PID)"
check "deleted product is gone"          404 "$(code $GW/products/$PID)"

echo "--- orders"
STOCK3() { curl -s $GW/products/3 | field stock; }
S0=$(STOCK3)
OUT=$(curl -s -H "$(A $C)" -H "$J" -d '{"items":[{"product_id":1,"quantity":2,"unit_price_cents":1},{"product_id":3,"quantity":1}]}' $GW/orders)
echo "$OUT" | grep -q '"total_cents":7300' && echo "ok   order total is computed by the server (client price ignored)" || { echo "FAIL order: $OUT"; fail=1; }
OID=$(echo "$OUT" | field id)
check "stock was reserved"               "$((S0-1))" "$(STOCK3)"
check "not enough stock"                 400 "$(code -H "$(A $C)" -H "$J" -d '{"items":[{"product_id":3,"quantity":99}]}' $GW/orders)"
check "stock unchanged after failure"    "$((S0-1))" "$(STOCK3)"
check "unknown product"                  404 "$(code -H "$(A $C)" -H "$J" -d '{"items":[{"product_id":999,"quantity":1}]}' $GW/orders)"
check "empty order"                      400 "$(code -H "$(A $C)" -H "$J" -d '{"items":[]}' $GW/orders)"
check "duplicate lines"                  400 "$(code -H "$(A $C)" -H "$J" -d '{"items":[{"product_id":1,"quantity":1},{"product_id":1,"quantity":1}]}' $GW/orders)"
check "manager cannot place orders"      403 "$(code -H "$(A $M)" -H "$J" -d '{"items":[{"product_id":1,"quantity":1}]}' $GW/orders)"
check "owner reads order"                200 "$(code -H "$(A $C)" $GW/orders/$OID)"
check "other customer gets 404"          404 "$(code -H "$(A $C2)" $GW/orders/$OID)"
check "other customer list is empty"     "[]" "$(curl -s -H "$(A $C2)" $GW/orders)"
check "manager sees any order"           200 "$(code -H "$(A $M)" $GW/orders/$OID)"
check "customer cannot change status"    403 "$(code -X PATCH -H "$(A $C)" -H "$J" -d '{"status":"paid"}' $GW/orders/$OID/status)"
check "cannot skip to shipped"           400 "$(code -X PATCH -H "$(A $M)" -H "$J" -d '{"status":"shipped"}' $GW/orders/$OID/status)"
check "other customer cannot cancel"     404 "$(code -X POST -H "$(A $C2)" $GW/orders/$OID/cancel)"
check "customer cancels pending order"   200 "$(code -X POST -H "$(A $C)" $GW/orders/$OID/cancel)"
check "stock came back"                  "$S0" "$(STOCK3)"
check "cancelled order cannot be paid"   400 "$(code -X PATCH -H "$(A $M)" -H "$J" -d '{"status":"paid"}' $GW/orders/$OID/status)"
OID2=$(curl -s -H "$(A $C)" -H "$J" -d '{"items":[{"product_id":2,"quantity":1}]}' $GW/orders | field id)
check "manager marks paid"               200 "$(code -X PATCH -H "$(A $M)" -H "$J" -d '{"status":"paid"}' $GW/orders/$OID2/status)"
check "customer cannot cancel paid"      400 "$(code -X POST -H "$(A $C)" $GW/orders/$OID2/cancel)"

echo "--- dashboard"
check "customer refused"                 403 "$(code -H "$(A $C)" $GW/dashboard/summary)"
check "manager reads summary"            200 "$(code -H "$(A $M)" $GW/dashboard/summary)"
check "manager cannot force refresh"     403 "$(code -X POST -H "$(A $M)" $GW/dashboard/refresh)"
check "admin refreshes"                  200 "$(code -X POST -H "$(A $AD)" $GW/dashboard/refresh)"
SUM=$(curl -s -H "$(A $M)" $GW/dashboard/summary)
echo "$SUM" | grep -q '"paid":1' && echo "ok   summary counts the paid order" || { echo "FAIL summary: $SUM"; fail=1; }

echo "--- browser session: cookie + CSRF"
JAR=$(mktemp); HDR=$(mktemp)
# A browser first loads some page: that is when it receives the CSRF token.
curl -s -o /dev/null -c $JAR -D $HDR -H "Origin: $ORIGIN" $GW/products
TOKEN=$(grep -i '^x-csrf-token:' $HDR | tr -d '\r' | awk '{print $2}')
[ -n "$TOKEN" ] && echo "ok   gateway issued a CSRF token" || { echo "FAIL no CSRF token"; fail=1; }
check "login with cookie jar"            200 "$(code -b $JAR -c $JAR -H "Origin: $ORIGIN" -H "X-CSRF-Token: $TOKEN" -H "$J" -d "{\"email\":\"$EMAIL\",\"password\":\"correct horse\"}" $GW/auth/login)"
grep -q "shop_session" $JAR && echo "ok   session cookie was set" || { echo "FAIL no session cookie"; fail=1; }
grep -i "shop_session" $JAR | grep -qi "#HttpOnly" && echo "ok   session cookie is HttpOnly" || { echo "FAIL cookie not HttpOnly"; fail=1; }
check "cookie authenticates a read"      200 "$(code -b $JAR $GW/auth/me)"
BODY='{"items":[{"product_id":1,"quantity":1}]}'
check "cookie POST without CSRF token"   403 "$(code -b $JAR -H "$J" -d "$BODY" $GW/orders)"
check "cookie POST with wrong token"     403 "$(code -b $JAR -H "X-CSRF-Token: forged" -H "$J" -d "$BODY" $GW/orders)"
check "cookie POST from evil origin"     403 "$(code -b $JAR -H "Origin: https://evil.example" -H "X-CSRF-Token: $TOKEN" -H "$J" -d "$BODY" $GW/orders)"
check "cookie POST with token + origin"  201 "$(code -b $JAR -H "Origin: $ORIGIN" -H "X-CSRF-Token: $TOKEN" -H "$J" -d "$BODY" $GW/orders)"
check "bearer POST needs no CSRF token"  201 "$(code -H "$(A $C)" -H "$J" -d "$BODY" $GW/orders)"
check "logout clears the cookie"         204 "$(code -X POST -b $JAR -c $JAR -H "Origin: $ORIGIN" -H "X-CSRF-Token: $TOKEN" $GW/auth/logout)"
check "after logout the cookie is gone"  401 "$(code -b $JAR $GW/auth/me)"

echo "--- CORS"
check "allowed origin: preflight"       200 "$(code -X OPTIONS -H "Origin: $ORIGIN" -H 'Access-Control-Request-Method: POST' -H 'Access-Control-Request-Headers: content-type,x-csrf-token' $GW/orders)"
ALLOW=$(curl -s -o /dev/null -D - -X OPTIONS -H "Origin: $ORIGIN" -H 'Access-Control-Request-Method: POST' $GW/orders | grep -i '^access-control-allow-origin' | tr -d '\r')
[ -n "$ALLOW" ] && echo "ok   allowed origin gets CORS headers" || { echo "FAIL no CORS header for allowed origin"; fail=1; }
EVIL=$(curl -s -o /dev/null -D - -X OPTIONS -H "Origin: https://evil.example" -H 'Access-Control-Request-Method: POST' $GW/orders | grep -i '^access-control-allow-origin' | tr -d '\r')
[ -z "$EVIL" ] && echo "ok   evil origin gets NO CORS headers" || { echo "FAIL evil origin allowed: $EVIL"; fail=1; }

echo "--- hardening"
check "oversized body"                   413 "$(head -c 3000000 /dev/zero | tr '\0' 'a' | code -H "$(A $C)" -H "$J" --data-binary @- $GW/orders)"
check "malformed JSON"                   400 "$(code -H "$(A $C)" -H "$J" -d '{oops' $GW/orders)"
HEADERS=$(curl -s -o /dev/null -D - $GW/products)
echo "$HEADERS" | grep -qi '^x-content-type-options: nosniff' && echo "ok   security headers present" || { echo "FAIL missing security headers"; fail=1; }
rm -f $JAR $HDR $PNG
[ $fail = 0 ] && echo "ALL OK" || { echo "SOME CHECKS FAILED"; exit 1; }
