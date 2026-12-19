#!/usr/bin/env sh
# Every English document has Russian and Chinese mirrors, and the other way round.
#
# `docs/ru/<name>.md` and `docs/zh/<name>.md` must have `docs/<name>.md`, and every English
# document must have both translations. The check is about pairs, not about content: a
# translation can lag, but a missing file is a broken link for a reader.
#
# Usage: check-docs.sh
set -e

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

status=0

for group in README CHANGELOG RELEASE_NOTES; do
    for suffix in md ru.md zh.md; do
        file="$group.$suffix"
        if [ ! -f "$file" ]; then
            echo "check-docs: missing $file" >&2
            status=1
        fi
    done
done

for lang in ru zh; do
    lang_dir="docs/$lang"

    for file in docs/*.md; do
        [ -e "$file" ] || continue
        name=$(basename "$file")
        if [ ! -f "$lang_dir/$name" ]; then
            echo "check-docs: $file has no $lang mirror at $lang_dir/$name" >&2
            status=1
        fi
    done

    for file in "$lang_dir"/*.md; do
        [ -e "$file" ] || continue
        name=$(basename "$file")
        if [ ! -f "docs/$name" ]; then
            echo "check-docs: $file has no English original at docs/$name" >&2
            status=1
        fi
    done
done

if [ "$status" -ne 0 ]; then
    echo "" >&2
    echo "Documentation is published in English, Russian and Chinese; add the missing file." >&2
fi

exit "$status"
