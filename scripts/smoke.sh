#!/usr/bin/env bash
# v1 end-to-end smoke test (spec/plan-v1.md phase 8.4): fresh RAD_HOME ->
# hub init -> config repo with one repo -> serve -> API/login/registry checks.
# Usage: devbox run -- bash scripts/smoke.sh   (needs rad, git, sops, ssh-to-age)
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
W=$(mktemp -d /tmp/hub-smoke.XXXXXX)
trap 'pkill -f "$W/hubbin" 2>/dev/null; rm -rf "$W"' EXIT
export RAD_HOME=$W/home
HUB_DATA=$W/data
PORT=18090

echo "== build"
cargo build -q -p hub
cp /Users/home/rust-target/debug/hub "$W/hubbin" 2>/dev/null || cp "$(cargo metadata --format-version 1 | python3 -c 'import json,sys;print(json.load(sys.stdin)["target_directory"])')/debug/hub" "$W/hubbin"

echo "== init (node key + private config repo)"
OUT=$("$W/hubbin" init)
echo "$OUT"
CFG_RID=$(echo "$OUT" | sed -n 's/HUB_CONFIG_RID: //p')
HUB_DID=$(echo "$OUT" | sed -n 's/HUB DID: //p')

echo "== create demo repo and list it in the config"
mkdir -p "$W/demo" && cd "$W/demo"
git init -q -b main && echo "# demo" > README.md && git add . && git -c user.name=t -c user.email=t@t commit -q -m init
rad init --name demo --default-branch main --public --no-confirm >/dev/null
DEMO_RID=$(rad .)
CFG_DIR=$RAD_HOME/storage/${CFG_RID#rad:}
WT=$W/cfgwt && mkdir -p "$WT"
git --git-dir=$CFG_DIR --work-tree=$WT checkout -f main >/dev/null
python3 - "$WT/hub.yaml" "$DEMO_RID" <<'PY'
import sys
p, rid = sys.argv[1], sys.argv[2]
s = open(p).read().replace("repos: []", f"repos:\n  - alias: demo\n    rid: {rid}\n    ci:\n      enabled: true")
open(p, "w").write(s)
PY
git --git-dir=$CFG_DIR --work-tree=$WT add -A
git --git-dir=$CFG_DIR --work-tree=$WT -c user.name=t -c user.email=t@t commit -q -m "add demo"

echo "== serve"
HUB_DATA=$HUB_DATA HUB_CONFIG_RID=$CFG_RID HUB_LISTEN=127.0.0.1:$PORT HUB_WEB_ROOT=$ROOT/web/build "$W/hubbin" serve > "$W/serve.log" 2>&1 &
sleep 8
B=http://127.0.0.1:$PORT

fail=0
check() { # name expected actual
  if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1 (want $2 got $3)"; fail=1; fi
}
check "healthz" "ok" "$(curl -s $B/healthz)"
check "readyz" "200" "$(curl -s -o /dev/null -w %{http_code} $B/readyz)"
check "web /" "200" "$(curl -s -o /dev/null -w %{http_code} $B/)"
check "repos list" "demo" "$(curl -s $B/api/hub/v1/repos | python3 -c 'import json,sys;print(json.load(sys.stdin)["items"][0]["alias"])')"
check "tree" "README.md" "$(curl -s $B/api/hub/v1/repos/demo/tree/HEAD/ | python3 -c 'import json,sys;print(json.load(sys.stdin)["items"][0]["path"])')"
check "raw" "# demo" "$(curl -s $B/api/hub/v1/repos/demo/raw/HEAD/README.md)"
check "clone" "README.md" "$(git clone -q $B/demo.git $W/clone 2>/dev/null && ls $W/clone)"
check "admin no-cookie" "401" "$(curl -s -o /dev/null -w %{http_code} $B/api/hub/v1/admin/status)"
check "registry read open" "200" "$(curl -s -o /dev/null -w %{http_code} $B/auth/registry -H 'X-Forwarded-Method: GET' -H 'X-Forwarded-Uri: /v2/demo/manifests/v1')"
check "registry write denied" "503" "$(curl -s -o /dev/null -w %{http_code} $B/auth/registry -H 'X-Forwarded-Method: PUT' -H 'X-Forwarded-Uri: /v2/demo/manifests/v1')"
CH=$(curl -s -X POST $B/api/hub/v1/auth/challenge -H 'content-type: application/json' -d "{\"did\":\"$HUB_DID\"}")
check "challenge" "True" "$(echo "$CH" | python3 -c 'import json,sys;print(bool(json.load(sys.stdin).get("nonce")))')"

[ $fail = 0 ] && echo "SMOKE OK" || { echo "SMOKE FAILED"; tail -5 "$W/serve.log"; exit 1; }
