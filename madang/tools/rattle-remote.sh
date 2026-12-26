#!/usr/bin/env bash
# rattle-remote.sh [--workspace DIR] COMMAND: works with the real Rattle compiler on an x86-64 Linux server over ssh.
#   test                        compile all cargo tests with Rattle, without proofs, and run them
#   build PROGRAM [OPTION]...   compile a program without proofs (-O3 for a release), as BASE/bin/PROGRAM
#   prove                       check the proofs of ledger_core, given the contracts of the standard library
#   mutants                     check that `prove` refuses broken variants of ledger_core
# DIR is a workspace outside of this one, such as extensions/. Then `test` and `build` are about its crates, on the platform
# that DIR/platform leads to.
# RATTLE_HOST is the server's ssh name. RATTLE_BASE (default /opt/rattle-build) is a folder there with upstream's checkout
# as src/, after its bootstrap. Every job sees and writes only that folder, has no network, and has capped memory and time.
set -euo pipefail
host=${RATTLE_HOST:?set RATTLE_HOST to the ssh name of the Rattle server}
base=${RATTLE_BASE:-/opt/rattle-build}
workspace=$(cd "$(dirname "$0")/.." && pwd)
extension= ws=ws
if [ "${1:-}" = --workspace ]; then
    extension=$(cd "${2:?which folder?}" && pwd) ws=ext; shift 2
    workspace=$(cd "$extension/platform" && pwd -P)
fi
command=${1:?which command? See the top of this file}; shift
memory=12G
case $command in
    test) job="python3 -I ws/tools/rattle.py tests $ws rt-tests && python3 -I ws/tools/rattle.py run rt-tests src/rattle" ;;
    build) program=${1:?which program?}; shift; job="python3 -I ws/tools/rattle.py build $ws src/rattle $program bin/$program $* && ls -la bin/$program" ;;
    prove) memory=20G job="ws/tools/rattle-prove.sh prove ws/crates/ledger_core" ;;
    mutants) memory=24G job="ws/tools/rattle-mutants.sh prove mutants ws/crates/ledger_core" ;;
    *) echo "unknown command: $command" >&2; exit 2 ;;
esac
if [ -n "$extension" ]; then
    case $command in test | build) ;; *) echo "$command is only for the platform" >&2; exit 2 ;; esac
    COPYFILE_DISABLE=1 tar -C "$extension" --no-xattrs --exclude .DS_Store --exclude target --exclude ./platform -czf - . |
        ssh -o BatchMode=yes "$host" "set -e; cd '$base'; rm -rf ext; mkdir ext; tar --no-same-owner -C ext -xzf -; ln -s ../ws ext/platform"
fi
COPYFILE_DISABLE=1 tar -C "$workspace" --no-xattrs --exclude .DS_Store --exclude target --exclude node_modules --exclude ./assets --exclude ./web/test -czf - . |
    ssh -o BatchMode=yes "$host" "
set -e; cd '$base'; rm -rf ws rt-tests mutants; mkdir ws; tar --no-same-owner -C ws -xzf -
exec systemd-run --quiet --collect --wait --pipe --unit=rattle-job-\$\$ \
  -p MemoryMax=$memory -p MemorySwapMax=0 -p OOMScoreAdjust=1000 -p AllowedCPUs=0-11 -p CPUWeight=20 -p IOWeight=20 -p Nice=15 \
  -p LimitNOFILE=65536 -p RuntimeMaxSec=${LIMIT:-300} -p ProtectSystem=strict -p ReadWritePaths='$base' -p ProtectHome=yes -p PrivateTmp=yes \
  -p PrivateNetwork=yes -p NoNewPrivileges=yes -p CapabilityBoundingSet= -p 'InaccessiblePaths=${RATTLE_HIDDEN:--/run/docker.sock}' \
  -p WorkingDirectory='$base' -p Environment=HOME='$base/home' -p Environment=RATTLE_DIR='$base/src/rattle' /bin/bash -c '$job' 2>&1"
