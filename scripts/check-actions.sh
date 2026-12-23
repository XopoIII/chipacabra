#!/usr/bin/env sh
# Workflow actions must be pinned to full commit SHAs, and no workflow may
# execute a script fetched from a mutable branch such as `main`.
set -eu

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

status=0
for workflow in .github/workflows/*.yml; do
    [ -f "$workflow" ] || continue
    if grep -nE '^[[:space:]]*(- )?uses:[[:space:]]+[^[:space:]]+@[^[:space:]]+' "$workflow" \
        | grep -vE '@[0-9a-f]{40}([[:space:]]|$)' >/tmp/chipacabra-unpinned-actions.$$; then
        echo "check-actions: unpinned action in $workflow:" >&2
        cat /tmp/chipacabra-unpinned-actions.$$ >&2
        status=1
    fi
    if grep -nE 'raw\.githubusercontent\.com/[^/]+/[^/]+/(main|master)/' "$workflow" >/tmp/chipacabra-mutable-raw.$$; then
        echo "check-actions: mutable raw.githubusercontent.com URL in $workflow:" >&2
        cat /tmp/chipacabra-mutable-raw.$$ >&2
        status=1
    fi
done
rm -f /tmp/chipacabra-unpinned-actions.$$ /tmp/chipacabra-mutable-raw.$$
exit "$status"
