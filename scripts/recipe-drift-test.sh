#!/usr/bin/env bash
# Tests scripts/recipe-drift.sh against a fake artcraft-cloud: a local git repo with release tags
# and a local HTTP server standing in for raw.githubusercontent.com and ghcr.io. No network.
#
#   scripts/recipe-drift-test.sh
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
server_pid=
cleanup() { [ -n "$server_pid" ] && kill "$server_pid" 2>/dev/null; rm -rf "$work"; }
trap cleanup EXIT
recipe=deploy/cloud-init/artcraft-cloud.yaml
copy=crates/server/templates/artcraft-cloud.yaml

# Fake artcraft-cloud: main, a PR branch and two releases with different recipes.
up=$work/upstream
git init -q -b main "$up"
mkdir -p "$up/deploy/cloud-init"
commit() { # commit MESSAGE
  git -C "$up" add -A && git -C "$up" -c user.name=t -c user.email=t@t commit -qm "$1"
}
raw_snapshot() { # raw_snapshot REF: the recipe at REF, as raw.githubusercontent.com serves it
  mkdir -p "$work/http/$1/deploy/cloud-init"
  git -C "$up" show "$1:$recipe" >"$work/http/$1/$recipe"
}
printf '#cloud-config\n# recipe 0.2.0\n' >"$up/$recipe"; commit "0.2.0"; git -C "$up" tag v0.2.0
printf '#cloud-config\n# recipe 0.3.0\n' >"$up/$recipe"; commit "0.3.0"; git -C "$up" tag v0.3.0
git -C "$up" branch feat/recipe-change
for r in v0.2.0 v0.3.0 main feat/recipe-change; do raw_snapshot "$r"; done
mkdir -p "$work/http/v2/gheiler/artcraft-cloud/manifests"
echo '{"token":"t"}' >"$work/http/token"

# One server for both: /<ref>/<path> (raw) and /token, /v2/.../manifests/<version> (ghcr).
cat >"$work/serve.py" <<'PY'
import http.server, os, sys
root = sys.argv[1]
class H(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *a, **k): super().__init__(*a, directory=root, **k)
    def translate_path(self, path): return super().translate_path(path.split("?")[0])
    def log_message(self, *a): pass
s = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
open(os.path.join(root, "..", "port"), "w").write(str(s.server_port))
s.serve_forever()
PY
python3 "$work/serve.py" "$work/http" &
server_pid=$!
for _ in $(seq 1 50); do [ -s "$work/port" ] && break; sleep 0.1; done
base=http://127.0.0.1:$(cat "$work/port")

# A copy of this repo's scripts, with its own template and ref.
web=$work/web
mkdir -p "$web/scripts" "$web/crates/server/templates"
cp "$here/scripts/sync-cloud-init.sh" "$here/scripts/recipe-drift.sh" "$web/scripts/"
git -C "$web" init -q

pass=0
case_() { # case_ NAME REF COPY_FROM WANT_EXIT WANT_TEXT
  local name=$1 ref=$2 from=$3 want=$4 text=$5 out code
  echo "$ref" >"$web/scripts/cloud-init.ref"
  if [ "$from" = drifted ]; then
    { git -C "$up" show "v0.3.0:$recipe"; echo "# edited by hand"; } >"$web/$copy"
  else
    git -C "$up" show "$from:$recipe" >"$web/$copy"
  fi
  set +e
  out=$(ARTCRAFT_CLOUD_GIT=$up ARTCRAFT_GHCR=$base CLOUD_INIT_RAW=$base \
    bash "$web/scripts/recipe-drift.sh" 2>&1)
  code=$?
  set -e
  if [ "$code" = "$want" ] && grep -qF -- "$text" <<<"$out"; then
    echo "ok   $name (exit $code)"
    pass=$((pass + 1))
  else
    echo "FAIL $name: exit $code, want $want and '$text'. Output:"
    # shellcheck disable=SC2001
    sed 's/^/     /' <<<"$out"
    exit 1
  fi
}

touch "$work/http/v2/gheiler/artcraft-cloud/manifests/0.3.0"
case_ "identical copy at the newest release" v0.3.0 v0.3.0 0 "Recipe drift: OK"
case_ "copy edited by hand" v0.3.0 drifted 1 "differs from gheiler/artcraft-cloud@v0.3.0"
case_ "pinned to an older release" v0.2.0 v0.2.0 1 "artcraft-cloud released v0.3.0"
rm "$work/http/v2/gheiler/artcraft-cloud/manifests/0.3.0"
case_ "newer tag, image not published yet" v0.2.0 v0.2.0 0 "is not published yet"
case_ "pinned to a recipe PR branch" feat/recipe-change feat/recipe-change 0 "not a release tag"
git -C "$up" branch -qD feat/recipe-change
rm -r "$work/http/feat"
case_ "pinned branch merged and deleted" feat/recipe-change main 1 "no longer a branch or tag"
case_ "ref without the recipe" v9.9.9 v0.3.0 1 "Could not read"
echo "recipe-drift: $pass cases passed"
