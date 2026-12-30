#!/usr/bin/env bash
# usage: check-all.sh
# Runs all checks that this machine can do on the whole workspace, at the same time, and reports each by itself.
# The exit status is 0 only if all of them pass. README.md says what each one covers.
set -u -m  # with -m each part is a process group, so that a signal ends its children too
cd "$(dirname "$0")/.."
home=${RATTLE_CHECK_HOME:-$PWD/$(cat tools/rattle-check/default-home)}
parts=(clippy tests subset_lint twin_check rattle_check)

clippy() {
    cargo clippy --quiet --workspace --all-targets --jobs 4 -- -D warnings
}

tests() {
    cargo test --quiet --workspace --no-fail-fast --jobs 4
}

subset_lint() {
    python3 -I -B tools/subset_lint.py "$home/repo/rattle/library" crates/*/src
}

# A crate whose root is `lib.rt` has a twin for cargo.
twin_check() {
    local status=0 proved
    for proved in crates/*/src/lib.rt; do
        python3 -I -B tools/twin_check.py "$proved" "${proved%/src/lib.rt}/rustc/lib.rs" || status=1
    done
    return $status
}

rattle_check() {
    tools/rattle-check.sh
}

logs=$(mktemp -d)
pids=()
trap 'rm -rf "$logs"' EXIT
trap 'for pid in "${pids[@]}"; do kill -- "-$pid" 2>/dev/null; done; exit 130' INT TERM

for part in "${parts[@]}"; do
    {
        SECONDS=0
        $part
        status=$?
        echo "$SECONDS" > "$logs/$part.seconds"
        exit $status
    } > "$logs/$part" 2>&1 < /dev/null &
    pids+=($!)
done

failed=()
for index in "${!parts[@]}"; do
    part=${parts[index]}
    if wait "${pids[index]}"; then
        result=ok
    else
        result=FAILED
        failed+=("$part")
        sed 's/^/    /' "$logs/$part"
    fi
    echo "$part: $result ($(cat "$logs/$part.seconds" 2>/dev/null || echo '?') s)"
done

if [ ${#failed[@]} -gt 0 ]; then
    echo "check-all: FAILED: ${failed[*]}"
    exit 1
fi
echo "check-all: all passed. Nothing was tested with PostgreSQL, that is tools/postgres-tests.sh."
