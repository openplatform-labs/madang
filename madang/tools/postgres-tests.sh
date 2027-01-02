#!/usr/bin/env bash
# usage: postgres-tests.sh [part...]
# Runs the tests that need PostgreSQL, and those of the kernel and of the whole program once more with their records in
# PostgreSQL. It starts a server of its own with docker, which is gone afterwards.
# The parts are breaking, kernel, modules, program, changing, running, letters, evidence and killing; all of
# them without one.
# POSTGRES_IMAGE is the image, LOGS a folder for what the tests say. `running` needs node and target/release/madang, or
# PROGRAM, `letters` needs node and target/release/examples/letters, or LETTERS, and `evidence` needs Chrome and
# madang_shop beside PROGRAM.
set -u
cd "$(dirname "$0")/.."
if ! docker info > /dev/null 2>&1; then
    echo "postgres-tests: SKIPPED, docker doesn't answer. Nothing about PostgreSQL has been tested."
    exit 2
fi
folder=$(mktemp -d)
logs=${LOGS:-$folder}
name=madang-test-$$
trap 'docker rm -f -v "$name" > /dev/null 2>&1; rm -rf "$folder"' EXIT
trap 'exit 130' INT TERM

# The container reads the password as another user. Nobody else gets into the folder.
(umask 077; head -c 24 /dev/urandom | base64 | tr -d '+/=\n' > "$folder/password")
chmod 644 "$folder/password"
(umask 077; cat "$folder/password" > "$folder/own-password")
port=$(python3 -I -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
docker run -d --name "$name" -p "127.0.0.1:$port:5432" --shm-size 256m \
    -e POSTGRES_USER=madang -e POSTGRES_DB=madang -e POSTGRES_PASSWORD_FILE=/run/password \
    -v "$folder/password:/run/password:ro" "${POSTGRES_IMAGE:-postgres:18}" \
    -c max_connections=300 > /dev/null || exit 1
for _ in $(seq 60); do
    # Over TCP, because the server that only sets things up doesn't listen there.
    docker exec "$name" pg_isready -q -h 127.0.0.1 -U madang && break
    sleep 0.5
done
export MADANG_TEST_POSTGRES=127.0.0.1:$port MADANG_TEST_POSTGRES_PASSWORD_FILE=$folder/own-password \
    MADANG_TEST_CONTAINER=$name

wanted=${*:-breaking kernel modules program changing running letters evidence killing}
part() {
    local part=$1 begun=$SECONDS
    shift
    [[ " $wanted " == *" $part "* ]] || return 0
    if "$@" > "$logs/$part" 2>&1; then
        echo "$part: ok ($((SECONDS - begun)) s)," \
            "$(grep -Eo '[0-9]+ passed|^ok  ' "$logs/$part" | awk '{n += $1 == "ok" ? 1 : $1} END {print n}') tests"
    else
        touch "$folder/failed"
        sed 's/^/    /' "$logs/$part"
        echo "$part: FAILED ($((SECONDS - begun)) s)"
    fi
}

# The others take a program that is there already.
if [[ " $wanted " =~ \ (breaking|killing|kernel|modules|program|changing)\  ]]; then
    cargo test --quiet --workspace --no-run || exit 1
fi
# These two are about time, so they are alone.
part breaking cargo test --quiet -p mkernel --test kernel -- postgres:: home:: post:: --ignored --skip a_server_that_is_killed
if [[ " $wanted " == *" killing "* ]]; then
    (for _ in 1 2 3 4; do sleep 4; docker kill "$name" && docker start "$name"; done) > /dev/null 2>&1 &
    part killing cargo test --quiet -p mkernel --test kernel -- a_server_that_is_killed --ignored --nocapture
    wait
fi
# It stops the server, so it is alone too.
part running node crates/madang/tests/postgres.mjs "${PROGRAM:-target/release/madang}"
part letters node crates/madang/tests/letters.mjs "${LETTERS:-target/release/examples/letters}"
part evidence node web/test/flow/evidence.mjs "${PROGRAM:-target/release/madang}"
# The first four are about the files, and the rest about what only a database in memory is strict about.
part kernel cargo test --quiet -p mkernel --test kernel -- --skip crash:: --skip snapshots:: --skip oldfiles:: --skip speed:: \
    --skip a_computation_can_only_read_what_it_declares --skip a_form_that_would_save_something_else_is_a_mistake \
    --skip a_handler_can_not_set_what_will_not_be_saved &
modules=()
for crate in crates/app_*; do modules+=(-p "${crate#crates/}"); done
part modules cargo test --quiet "${modules[@]}" -p mui &
part program cargo test --quiet -p madang --test program &
part changing cargo test --quiet -p mprogram --test files &
wait
[ ! -e "$folder/failed" ]
