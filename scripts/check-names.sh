#!/usr/bin/env bash
# Refuses names that must stay out of TheaBBS (decision D-66).
#
# The names are kept outside the repository, one extended regular expression
# per line (case is ignored, lines starting with # are comments), in
#   ${THEABBS_FORBIDDEN:-$HOME/TheaBBS_Secrets/forbidden_names.txt}
# The check reports only where a name was found, never the name.
#
#   scripts/check-names.sh            every file git would keep, and their paths
#   scripts/check-names.sh --staged   what is about to be committed (pre-commit)
#   scripts/check-names.sh --msg FILE a commit message (commit-msg)
#   scripts/check-names.sh --push     every commit about to be pushed (pre-push)
#   scripts/check-names.sh --install  installs the three git hooks
#   scripts/check-names.sh --if-listed   as with no option, but passes (saying
#                                     so) where there is no list: a clone
#                                     without the maintainer's list, as
#                                     scripts/check.sh runs it
set -euo pipefail
cd "$(dirname "$0")/.."

LIST="${THEABBS_FORBIDDEN:-$HOME/TheaBBS_Secrets/forbidden_names.txt}"
if [ "${1:-}" = "--if-listed" ]; then
    if [ ! -r "$LIST" ]; then
        echo "check-names: skipped: no list of forbidden names here (the maintainer keeps it)."
        exit 0
    fi
    shift
fi
if [ ! -r "$LIST" ]; then
    echo "check-names: the list of forbidden names is missing: $LIST" >&2
    echo "check-names: refusing until it is there (see docs/DECISIONS.md D-66)." >&2
    exit 1
fi
PATTERNS="$(mktemp)"
trap 'rm -f "$PATTERNS"' EXIT
grep -vE '^[[:space:]]*(#|$)' "$LIST" > "$PATTERNS" || true
if [ ! -s "$PATTERNS" ]; then
    echo "check-names: $LIST holds no names; refusing." >&2
    exit 1
fi

found=0
report() { # reads "where" lines on stdin, prints them, remembers a find
    local line
    while IFS= read -r line; do
        echo "check-names: forbidden name in $line" >&2
        found=1
    done
}
# git grep prints path:line:text; keep only path:line.
places() { sed -E 's/^(([^:]*:){1,2}[0-9]+):.*/\1/; s/^Binary file (.*) matches$/\1 (binary)/'; }

case "${1:-}" in
    --install)
        for hook in pre-commit commit-msg pre-push; do
            case "$hook" in
                pre-commit) arg='--staged' ;;
                commit-msg) arg='--msg "$1"' ;;
                pre-push) arg='--push' ;;
            esac
            printf '#!/bin/sh\nexec "$(git rev-parse --show-toplevel)/scripts/check-names.sh" %s\n' "$arg" \
                > ".git/hooks/$hook"
            chmod +x ".git/hooks/$hook"
        done
        echo "check-names: hooks installed."
        exit 0
        ;;
    --staged)
        report < <(git grep --cached -n -i -E -f "$PATTERNS" | places)
        report < <(git diff --cached --name-only --diff-filter=ACMR | grep -n -i -E -f "$PATTERNS" | sed 's/:.*//; s/^/a file name, staged file #/')
        ;;
    --msg)
        report < <(grep -n -i -E -f "$PATTERNS" "$2" | sed -E 's/^([0-9]+):.*/the commit message, line \1/')
        ;;
    --push)
        zero=0000000000000000000000000000000000000000
        while read -r _local sha _remote _remote_sha; do
            [ "$sha" = "$zero" ] && continue
            # Every commit being pushed that the remote doesn't already have.
            # The remote's tip may be unknown here (not fetched), so ask git
            # for what no remote-tracking branch holds instead of a range.
            if ! commits="$(git rev-list "$sha" --not --remotes)"; then
                echo "check-names: cannot list the commits being pushed; refusing." >&2
                exit 1
            fi
            for c in $commits; do
                report < <(git log -1 --format=%B "$c" | grep -n -i -E -f "$PATTERNS" | sed -E "s/^([0-9]+):.*/commit ${c:0:12}'s message, line \1/")
                report < <(git grep -n -i -E -f "$PATTERNS" "$c" | places)
                report < <(git ls-tree -r --name-only "$c" | grep -n -i -E -f "$PATTERNS" | sed "s/:.*//; s/^/a file name in ${c:0:12}, entry #/")
            done
        done
        ;;
    "")
        report < <(git grep --untracked -n -i -E -f "$PATTERNS" | places)
        report < <(git ls-files -co --exclude-standard | grep -n -i -E -f "$PATTERNS" | sed 's/:.*//; s/^/a file name, listed file #/')
        ;;
    *)
        echo "check-names: unknown option $1" >&2
        exit 2
        ;;
esac

if [ "$found" = 1 ]; then
    echo "check-names: refused. Remove the names above (the list is $LIST)." >&2
    exit 1
fi
echo "check-names: clean."
