#!/usr/bin/env bash
# rattle-program.sh [OPTION]...: stands in for the program madang in the end-to-end checks. It runs the one that
# `rattle-remote.sh build madang` left on the server, on the server's 127.0.0.1, and brings its two ports here through ssh:
#   node web/test/e2e-base.mjs tools/rattle-program.sh assets
# RATTLE_PROGRAM names another one that was built there, such as that of an extension. The checks don't pass it on: see
# extensions/test/rattle-example.sh.
# A new start ends the one before it, as a killed ssh can't. `rattle-program.sh --clean` ends it and deletes its data.
set -euo pipefail
# The checks give a program no environment, so the settings may also be in target/rattle-env, as NAME=VALUE lines.
workspace=$(cd "$(dirname "$0")/.." && pwd)
[ ! -f "$workspace/target/rattle-env" ] || source "$workspace/target/rattle-env"
host=${RATTLE_HOST:?set RATTLE_HOST to the ssh name of the Rattle server}
base=${RATTLE_BASE:-/opt/rattle-build}
end="systemctl kill -s KILL rattle-e2e.service 2>/dev/null; systemctl reset-failed rattle-e2e.service 2>/dev/null"
[ "${1:-}" != --clean ] || exec ssh -o BatchMode=yes "$host" "$end; rm -rf '$base/e2e'"

port=$((20000 + RANDOM % 20000)) admin=$((40000 + RANDOM % 9000)) data=default options=()
while [ $# -gt 0 ]; do
    case $1 in
        --port) [ "$2" = 0 ] || port=$2; shift 2 ;;
        --admin-port) [ "$2" = 0 ] || admin=$2; shift 2 ;;
        --data) data=$(shasum <<< "$2" | cut -c1-12); shift 2 ;;
        --assets) shift 2 ;;
        *) options+=("$1"); shift ;;
    esac
done
{ printf '%s' "${MADANG_ADMIN_PASSWORD:-}"; } |
    ssh -o BatchMode=yes "$host" "$end; umask 077; mkdir -p '$base/e2e'; { printf MADANG_ADMIN_PASSWORD=; cat; } > '$base/e2e/environment'"
COPYFILE_DISABLE=1 tar -C "$workspace" --no-xattrs -czf - assets | ssh -o BatchMode=yes "$host" "tar --no-same-owner -C '$base/e2e' -xzf -"
exec ssh -o BatchMode=yes -o ExitOnForwardFailure=yes -L "$port:127.0.0.1:$port" -L "$admin:127.0.0.1:$admin" "$host" "exec systemd-run --quiet --collect --wait --pipe --unit=rattle-e2e \
  -p MemoryMax=4G -p MemorySwapMax=0 -p OOMScoreAdjust=1000 -p AllowedCPUs=0-11 -p CPUWeight=20 -p IOWeight=20 -p Nice=5 -p RuntimeMaxSec=600 \
  -p ProtectSystem=strict -p ReadWritePaths='$base/e2e' -p ProtectHome=yes -p PrivateTmp=yes -p NoNewPrivileges=yes -p CapabilityBoundingSet= \
  -p IPAddressDeny=any -p IPAddressAllow=localhost -p 'InaccessiblePaths=${RATTLE_HIDDEN:--/run/docker.sock}' \
  -p WorkingDirectory='$base/e2e' -p EnvironmentFile='$base/e2e/environment' \
  '$base/bin/${RATTLE_PROGRAM:-madang}' --data '$base/e2e/$data' --assets '$base/e2e/assets' --port $port --admin-port $admin ${options[*]:-}"
