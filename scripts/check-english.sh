#!/usr/bin/env sh
# Every artefact in this repository is written in English.
#
# Code, comments, documentation, commit bodies, agent instructions, prompts - all of it.
# The rule is enforced rather than agreed because a stray non-English word is invisible to
# a reviewer who does not read that language, and it is permanent once it lands.
#
# The exceptions are mirrors rather than originals:
#   * a translated top-level README named `README.<lang>.md` (`README.ru.md`, `README.zh.md`);
#   * translated documentation under `docs/<lang>/` (`docs/ru/`, `docs/zh/`);
#   * translated interface strings under `site/i18n/<lang>.mjs` and translated landing pages;
#   * translated desktop GUI catalogs under `crates/chipacabra-gui/ui/src/i18n/`.
# In every case the English file is canonical: a translation that drifts from it is a bug,
# and `scripts/check-docs.sh` keeps the pairs complete.
#
# WHAT IT LOOKS FOR: a LETTER outside ASCII - Cyrillic, Greek, CJK, a Latin letter carrying
# a diacritic. Not "any byte above 127": box-drawing characters and arrows are symbols and
# stay allowed, and `\p{L}` matches neither. `-CSD` is load-bearing: without it perl reads
# bytes, and every multi-byte character decodes into Latin-1 bytes that ARE letters.
#
# Usage: check-english.sh [<file> ...]   (no arguments: every tracked file)
set -e

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

if [ "$#" -eq 0 ]; then
    # shellcheck disable=SC2046  # intentional word splitting of tracked paths
    set -- $(git ls-files)
fi

status=0
for file in "$@"; do
    [ -f "$file" ] || continue
    case "$file" in
        # Build artefacts and dependencies.
        target/* | site/node_modules/* | site/dist/* | site/.astro/*) continue ;;
        # Generated documentation site pages and sidebar.
        site/src/content/docs/* | site/src/sidebar.generated.mjs) continue ;;
        # Lock files and binaries are not prose.
        *.lock | */package-lock.json | *.png | *.ico | *.icns) continue ;;
        # Translated top-level READMEs, changelog and release notes mirror English files.
        README.*.md | CHANGELOG.ru.md | CHANGELOG.zh.md | RELEASE_NOTES.ru.md | RELEASE_NOTES.zh.md) continue ;;
        # Translated documentation mirrors docs/<name>.md.
        docs/ru/*.md | docs/zh/*.md) continue ;;
        # Translated interface strings mirror site/i18n/en.mjs; translated landing pages
        # mirror site/content/index.mdx.
        site/i18n/ru.mjs | site/i18n/zh.mjs | site/content/ru/* | site/content/zh/*) continue ;;
        # Desktop GUI translation catalogs and their localization tests.
        crates/chipacabra-gui/ui/src/i18n/*.ts) continue ;;
        # TUI translation catalogs mirroring en.rs.
        crates/chipacabra-cli/src/tui/i18n/ru.rs | crates/chipacabra-cli/src/tui/i18n/zh.rs) continue ;;
    esac

    hits=$(perl -CSD -ne 'if (/(?=\P{ASCII})\p{L}/) { print "  $ARGV:$.: $_" }' -- "$file" 2>/dev/null || true)
    if [ -n "$hits" ]; then
        echo "check-english: non-English text in $file" >&2
        echo "$hits" >&2
        status=1
    fi
done

if [ "$status" -ne 0 ]; then
    echo "" >&2
    echo "Everything in this repository is written in English. Rewrite the lines above." >&2
fi

exit "$status"
