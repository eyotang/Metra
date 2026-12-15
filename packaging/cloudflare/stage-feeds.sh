#!/usr/bin/env bash
set -euo pipefail

registry=${1:?Provide the app registry}
destination=${2:?Provide a new directory for the static assets}

# Validate every directory name before using it in a path or contacting GitHub.
apps=$(jq -er '
  if type == "object" and has("metra") and all(to_entries[];
    (.key | test("\\A[a-z0-9]+(-[a-z0-9]+)*\\z")) and
    (.value | type == "string" and test("\\A[A-Za-z0-9][A-Za-z0-9-]*/[A-Za-z0-9][A-Za-z0-9._-]*\\z")))
  then to_entries[] | [.key, .value] | @tsv
  else error("Expected application directories, including metra, mapped to GitHub owner/repo names")
  end' "$registry")

# A fresh directory ensures that removed applications and old files cannot be published.
mkdir -p "$(dirname "$destination")"
mkdir "$destination"
while IFS=$'\t' read -r app repo; do
  release=$(gh api "repos/$repo/releases/latest")
  tag=$(jq -er 'select(.draft == false and .prerelease == false) | .tag_name' <<< "$release")
  digest=$(jq -er '.assets[] | select(.name == "latest.json" and .state == "uploaded") |
    .digest | select(test("^sha256:[0-9a-f]{64}$"))' <<< "$release")
  mkdir "$destination/$app"
  gh release download --repo "$repo" --pattern latest.json --dir "$destination/$app" -- "$tag"
  manifest="$destination/$app/latest.json"
  printf '%s  %s\n' "${digest#sha256:}" "$manifest" | sha256sum --check
  jq -e --arg tag "$tag" '.version | type == "string" and length > 0 and (. == $tag or ("v" + .) == $tag)' "$manifest" >/dev/null
done <<< "$apps"

# Keep the two existing Metra URLs working on the shared Worker.
cp "$(dirname "$0")/_redirects" "$destination/_redirects"
