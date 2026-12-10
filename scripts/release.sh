#!/usr/bin/env bash
# Bump versions, commit, tag and push a new release.
#
# Usage: scripts/release.sh vX.Y.Z
set -euo pipefail

if [[ $# -ne 1 ]]; then
	echo "usage: $0 vX.Y.Z" >&2
	exit 1
fi

tag="$1"
if [[ ! "$tag" =~ ^v([0-9]+\.[0-9]+\.[0-9]+)$ ]]; then
	echo "error: version must look like v0.3.0, got '$tag'" >&2
	exit 1
fi
version="${BASH_REMATCH[1]}"

cd "$(git rev-parse --show-toplevel)"

branch="$(git symbolic-ref --short HEAD)"
if [[ "$branch" != "main" ]]; then
	echo "error: releases must be cut from main (currently on '$branch')" >&2
	exit 1
fi

if [[ -n "$(git status --porcelain)" ]]; then
	echo "error: working tree is not clean" >&2
	exit 1
fi

if git rev-parse -q --verify "refs/tags/$tag" >/dev/null; then
	echo "error: tag $tag already exists" >&2
	exit 1
fi

lsp_toml="crates/yag-template-lsp/Cargo.toml"
pkg_json="editors/vscode/package.json"

# First top-level `version = "..."` in the [package] table.
perl -0pi -e 's/^version = "[^"]*"/version = "'"$version"'"/m' "$lsp_toml"
# Top-level (single-tab-indented) "version" field.
perl -0pi -e 's/^\t"version": "[^"]*"/\t"version": "'"$version"'"/m' "$pkg_json"
# Sync Cargo.lock with the new workspace version.
cargo update --workspace --quiet

if git diff --quiet -- "$lsp_toml" "$pkg_json"; then
	echo "error: version is already $version" >&2
	git checkout -- "$lsp_toml" "$pkg_json" Cargo.lock
	exit 1
fi

git add Cargo.lock "$lsp_toml" "$pkg_json"
git commit -m "release: bump versions to $tag"
git tag -s "$tag" -m "release $tag"

git push origin "$branch"
git push origin "$tag"
