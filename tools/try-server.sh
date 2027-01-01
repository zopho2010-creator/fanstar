#!/usr/bin/env bash
# Whether a server that was just installed works:  tools/try-server.sh <address> <user> <password>
# The page is there, one can sign in, and this computer (Linux, x86_64) gets its program whole and is let in.
set -euo pipefail
at=${1:?address} user=${2:?user} password=${3:?password}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
call() { curl -fsS -b "$work/jar" -c "$work/jar" -H "Origin: $at" -H 'x-fan: 1' -H 'content-type: application/json' "$@"; }

for _ in $(seq 30); do curl -fsS "$at/api/version" > "$work/version" 2>/dev/null && break; sleep 1; done
cat "$work/version"; echo
curl -fsS "$at/" | grep -q '<div id="root"'
echo 'page ok'
call "$at/api/login" -d "{\"username\":\"$user\",\"password\":\"$password\"}" > /dev/null
echo 'signed in'
curl -fsS "$at/install.sh" > "$work/install.sh"
bash -n "$work/install.sh"
sum=$(sed -n "s/^SUM_FAN_HOST=['\"]\{0,1\}\([0-9a-f]\{64\}\).*/\1/p" "$work/install.sh")
curl -fsS "$at/install/fan-host" -o "$work/fan-host"
[ -n "$sum" ] && [ "$(sha256sum < "$work/fan-host" | cut -d' ' -f1)" = "$sum" ]
chmod +x "$work/fan-host"
"$work/fan-host" pair --server "$at" --data "$work/host" --no-page > "$work/told" 2>&1 &
pairing=$!
for _ in $(seq 30); do code=$(grep -oE '[A-Z0-9]{4} [A-Z0-9]{4}' "$work/told" | head -1 | tr -d ' ' || true); [ -n "$code" ] && break; sleep 1; done
[ -n "$code" ] || { cat "$work/told"; exit 1; }
call "$at/api/pairings/$code" -d "{\"name\":\"try-$$\"}" > /dev/null
wait "$pairing"
echo 'computer let in'
