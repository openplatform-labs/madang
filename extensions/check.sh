#!/usr/bin/env bash
# usage: check.sh
# What this machine can check of the modules here: clippy, the tests, the words that Rattle doesn't know, and Rattle's
# reference front end. All at the same time. README.md says how to compile them with Rattle itself.
set -u
cd "$(dirname "$0")"
tools=platform/tools
home=${RATTLE_CHECK_HOME:-$PWD/platform/$(cat $tools/rattle-check/default-home)}
logs=$(mktemp -d)
trap 'rm -rf "$logs"' EXIT

clippy() { cargo clippy --quiet --workspace --all-targets -- -D warnings; }
tests() { cargo test --quiet --workspace --no-fail-fast; }
subset_lint() { python3 -I -B $tools/subset_lint.py "$home/repo/rattle/library" crates/*/src platform/crates/*/src; }
rattle_check() { $tools/rattle-check.sh --workspace "$PWD"; }

parts=(clippy tests subset_lint rattle_check)
pids=()
for part in "${parts[@]}"; do
    $part > "$logs/$part" 2>&1 < /dev/null &
    pids+=($!)
done
status=0
for index in "${!parts[@]}"; do
    part=${parts[index]}
    if wait "${pids[index]}"; then
        echo "$part: ok"
    else
        status=1
        sed 's/^/    /' "$logs/$part"
        echo "$part: FAILED"
    fi
done
exit $status
