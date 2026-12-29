#!/bin/sh
# Checks that the repository holds the project's own files alone, in one
# form on every system, and, given the commits a branch adds (`base` and
# `head`), that they are folded into a straight line of reader-sized
# commits that name their human authors alone. CI runs it on every pull
# request; `make tidy` runs it on the branch at hand against main.
set -eu

base="${1:-}"
head="${2:-HEAD}"
failed=0

say() {
    printf '%s\n' "$1"
    failed=1
}

# What .gitignore leaves out is never tracked: a file tracked before its
# pattern was added stays tracked until it is removed.
ignored=$(git ls-files -ci --exclude-standard)
[ -z "$ignored" ] || say "tracked, though .gitignore leaves them out:
$ignored"

# Text is UTF-8, its lines ending in LF, with no byte-order mark.
crlf=$(git ls-files --eol | awk -F '\t' '{ split($1, form, " ") } form[1] ~ /crlf|mixed/ { print $2 }')
[ -z "$crlf" ] || say "lines ending in CR LF, where the project's end in LF:
$crlf"
marked=$(git ls-files --eol | awk -F '\t' '{ split($1, form, " ") } form[1] == "i/lf" { print $2 }' |
    while IFS= read -r path; do
        [ "$(head -c 3 "$path" | od -An -tx1 | tr -d ' ')" != "efbbbf" ] || printf '%s\n' "$path"
    done)
[ -z "$marked" ] || say "beginning with a byte-order mark:
$marked"

# Names every system can hold: none differing from another only by case,
# none with a character some system refuses, none ending in a dot or space.
clashing=$(git ls-files | sort -f | uniq -di)
[ -z "$clashing" ] || say "names that differ from others only by case:
$clashing"
refused=$(git ls-files | grep -E '[<>:"|?*\\]|[. ]$|[. ]/' || true)
[ -z "$refused" ] || say "names some systems cannot hold:
$refused"

if [ -n "$base" ]; then
    merges=$(git log --merges --format='%h %s' "$base..$head")
    [ -z "$merges" ] || say "merge commits, where the branch is rebased onto main instead:
$merges"
    unfolded=$(git log --format='%h %s' "$base..$head" | grep -E '^[0-9a-f]+ (fixup|squash|amend)!' || true)
    [ -z "$unfolded" ] || say "commits still to fold, with git rebase --autosquash $base:
$unfolded"
    credited=$(git log --format='%h %(trailers:key=Co-authored-by,valueonly,separator=%x2C )' "$base..$head" |
        grep -iE 'claude|anthropic|copilot|openai|chatgpt|gemini|cursor' || true)
    generated=$(git log --format='%h %b' "$base..$head" | grep -iE 'generated (with|by)' || true)
    [ -z "$credited$generated" ] || say "commits crediting a tool, where commits name their human authors alone:
$credited$generated"
fi

[ "$failed" -eq 0 ] && echo "tidy"

exit "$failed"
