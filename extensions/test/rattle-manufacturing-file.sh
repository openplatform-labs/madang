#!/usr/bin/env bash
# Stands in for the plain program in manufacturing-file.mjs, as platform/tools/rattle-program.sh does, and first brings the
# folder `modules` of the data to the server:
#   node test/manufacturing-file.mjs test/rattle-manufacturing-file.sh platform/assets
set -euo pipefail
tools=$(cd "$(dirname "$0")/../platform/tools" && pwd)
[ ! -f "$tools/../target/rattle-env" ] || source "$tools/../target/rattle-env"
folder= last=
for word in "$@"; do
    [ "$last" != --data ] || folder=$word
    last=$word
done
# The name that rattle-program.sh gives the folder there.
data=${RATTLE_BASE:-/opt/rattle-build}/e2e/$(shasum <<< "$folder" | cut -c1-12)
mkdir -p "$folder/modules"
COPYFILE_DISABLE=1 tar -C "$folder" --no-xattrs -czf - modules |
    ssh -o BatchMode=yes "${RATTLE_HOST:?set RATTLE_HOST to the ssh name of the Rattle server}" \
        "umask 077; mkdir -p '$data'; rm -rf '$data/modules'; tar --no-same-owner -C '$data' -xzf -"
exec "$tools/rattle-program.sh" "$@"
