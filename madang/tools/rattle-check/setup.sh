#!/usr/bin/env bash
# usage: setup.sh
# Builds Rattle's reference front end in $RATTLE_CHECK_HOME (default: the path in `default-home`).
# It needs git, a stable Rust toolchain, python3, 1 GB of disk and 4 GB of memory, and takes about 10 minutes.
# A step whose result is there is skipped, so run it again after a failure. To start afresh, delete the folder.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
home=${RATTLE_CHECK_HOME:-$here/../../$(cat "$here/default-home")}
export RATTLE_CHECK_HOME=$home
commit=3237c1496bb7566637d2bacf51c67d8c984d4e56  # sources.list, Check.antt and library.py go with this version
mkdir -p "$home"

if [ ! -d "$home/repo" ]; then
    echo "1. fetching the sources of github.com/anthropics/rattle"
    rm -rf "$home/repo.new"
    git init -q "$home/repo.new"
    cd "$home/repo.new"
    git remote add origin https://github.com/anthropics/rattle.git
    git sparse-checkout set --no-cone --stdin < "$here/sources.list"
    git fetch -q --depth 1 --filter=blob:none origin "$commit"
    git checkout -q FETCH_HEAD
    mv "$home/repo.new" "$home/repo"
fi

if ! grep -q macho_uuid_of "$home/repo/antt/crates/antt-elab/src/artifact.rs"; then
    echo "2. patching antt, whose cache works only on Linux"
    patch -p1 -d "$home/repo" < "$here/antt-macos-cache.patch"
fi

if [ ! -x "$home/target/release/antt" ]; then
    echo "3. building antt"
    cd "$home/repo/antt"
    # The toolchain that upstream pins isn't needed. Without LTO the build stays below 4 GB.
    RUSTUP_TOOLCHAIN=stable CARGO_TARGET_DIR=$home/target cargo build --release --locked --package antt -j 4 \
        --config profile.release.lto=false --config profile.release.codegen-units=16
fi

echo "4. naming the items of Rattle's library"
python3 -I -B "$here/library.py"
echo "ready: $home"
