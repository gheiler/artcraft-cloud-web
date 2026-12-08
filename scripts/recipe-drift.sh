#!/usr/bin/env bash
# Fails when crates/server/templates/artcraft-cloud.yaml has fallen behind artcraft-cloud's
# recipe (deploy/cloud-init/artcraft-cloud.yaml). Run by .github/workflows/recipe-drift.yml every
# day and on every push and PR, so a new artcraft-cloud release shows up as a red check even when
# nothing is pushed here.
#
#   scripts/recipe-drift.sh
#
# Three checks, each failure prints its fix:
#   1. the copy is byte-identical to the recipe at the ref in scripts/cloud-init.ref
#      (scripts/sync-cloud-init.sh --check; a ref without the recipe fails too);
#   2. that ref still exists in gheiler/artcraft-cloud (a pinned PR branch that was merged and
#      deleted would otherwise leave the copy pinned to nothing);
#   3. a release tag ref (vX.Y.Z) is the newest release whose image is on ghcr.io. A newer tag
#      whose image is not published yet only warns: the wizard must not hand out a recipe whose
#      image is missing (the 0.2.0 outage; same rule as CD's recipe-ref job).
# A branch or main as the ref is a deliberate choice (a recipe change waiting in a PR): checks 1-2
# only, with a reminder to pin the release after the merge.
#
# Overrides for scripts/recipe-drift-test.sh: ARTCRAFT_CLOUD_GIT (git URL or path of
# artcraft-cloud), ARTCRAFT_GHCR (registry base URL), CLOUD_INIT_RAW (see sync-cloud-init.sh).
set -euo pipefail
cd "$(dirname "$0")/.."
git_url=${ARTCRAFT_CLOUD_GIT:-https://github.com/gheiler/artcraft-cloud.git}
ghcr=${ARTCRAFT_GHCR:-https://ghcr.io}
image=gheiler/artcraft-cloud
ref=$(tr -d ' \n' <scripts/cloud-init.ref 2>/dev/null || true)
ref=${ref:-main}
fail=0
error() { echo "::error title=Recipe drift::$*"; fail=1; }
warn() { echo "::warning title=Recipe drift::$*"; }

# 1. Content.
set +e
scripts/sync-cloud-init.sh --check
code=$?
set -e
case "$code" in
  0) ;;
  1) error "crates/server/templates/artcraft-cloud.yaml differs from artcraft-cloud@$ref. Fix: scripts/sync-cloud-init.sh, then cargo test -p server." ;;
  *) error "Could not read deploy/cloud-init/artcraft-cloud.yaml at artcraft-cloud@$ref (exit $code). Fix: point scripts/cloud-init.ref at a ref that has it (the newest release tag)." ;;
esac

# 2. The ref exists. ls-remote lists branches and tags; a full commit sha is taken as is.
refs=$(git ls-remote --heads --tags "$git_url") || {
  error "git ls-remote $git_url failed; cannot check scripts/cloud-init.ref."
  exit 1
}
if [[ "$ref" =~ ^[0-9a-f]{40}$ ]]; then
  warn "scripts/cloud-init.ref pins commit $ref; pin a release tag instead."
elif ! cut -f2 <<<"$refs" | grep -qxF -e "refs/heads/$ref" -e "refs/tags/$ref"; then
  error "scripts/cloud-init.ref names '$ref', which is no longer a branch or tag of artcraft-cloud (merged and deleted?). Fix: put the newest release tag in scripts/cloud-init.ref and run scripts/sync-cloud-init.sh."
fi

# 3. Behind the newest release?
latest=$(sed -nE 's#.*refs/tags/(v[0-9]+\.[0-9]+\.[0-9]+)$#\1#p' <<<"$refs" | sort -V | tail -n1)
image_published() { # image_published VERSION
  local token code
  token=$(curl -fsSL "$ghcr/token?scope=repository:$image:pull" | sed -nE 's/.*"token" *: *"([^"]+)".*/\1/p') || return 2
  code=$(curl -s -o /dev/null -w '%{http_code}' -H "Authorization: Bearer $token" \
    -H "Accept: application/vnd.oci.image.index.v1+json, application/vnd.docker.distribution.manifest.list.v2+json, application/vnd.docker.distribution.manifest.v2+json" \
    "$ghcr/v2/$image/manifests/$1")
  [ "$code" = 200 ]
}
case "$ref" in
  v[0-9]*)
    if [ -z "$latest" ]; then
      warn "artcraft-cloud has no vX.Y.Z tags; skipped the newest-release check."
    elif [ "$ref" = "$latest" ]; then
      echo "scripts/cloud-init.ref pins $ref, the newest artcraft-cloud release."
    elif [ "$(printf '%s\n%s\n' "$ref" "$latest" | sort -V | tail -n1)" = "$ref" ]; then
      error "scripts/cloud-init.ref pins $ref, but the newest artcraft-cloud release tag is $latest. Fix: point it at an existing release."
    elif image_published "${latest#v}"; then
      error "The wizard hands out the $ref recipe, but artcraft-cloud released $latest (image ghcr.io/$image:${latest#v} is published). Fix: merge CD's 'deploy: hand out the $latest recipe' PR, or run: echo $latest > scripts/cloud-init.ref && scripts/sync-cloud-init.sh"
    else
      warn "artcraft-cloud tagged $latest, but ghcr.io/$image:${latest#v} is not published yet; still handing out $ref."
    fi
    ;;
  *)
    warn "scripts/cloud-init.ref is '$ref', not a release tag (newest release: ${latest:-none}). Fine while a recipe change waits in an artcraft-cloud PR; after it is released, pin the tag."
    ;;
esac

if [ "$fail" = 0 ]; then echo "Recipe drift: OK (ref $ref)."; fi
exit "$fail"
