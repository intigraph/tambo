#!/bin/sh
# arming: ci Documentation workflow and pre-commit docs-links hook
set -eu
cd "$(dirname "$0")/.."
site=$(mktemp -d)
trap 'rm -rf "$site"' EXIT HUP INT TERM
# Match Pages' /tambo/ base, including the generated 404 page's root link.
mdbook build docs/book --dest-dir "$site/tambo"
# lychee's max_retries does not cover HTTP 5xx. Repeat the whole check when a
# server error was reported; every other failure stays final.
for delay in 10 20 0; do
  status=0
  report=$(scripts/check-doc-links.sh --root-dir "$site" README.md "$site/tambo/**/*.html" 2>&1) || status=$?
  printf '%s\n' "$report"
  [ "$status" -ne 0 ] && [ "$delay" -ne 0 ] || break
  printf '%s\n' "$report" | grep -q '^\[5[0-9][0-9]\] ' || break
  echo "A linked server returned an error; checking again in ${delay}s." >&2
  sleep "$delay"
done
exit "$status"
