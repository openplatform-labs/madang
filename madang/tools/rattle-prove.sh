#!/usr/bin/env bash
# rattle-prove.sh OUT CRATE_DIR: checks the proofs of one crate that depends only on the standard library.
# Runs on x86-64 Linux in upstream's rattle/ folder (RATTLE_DIR), after its bootstrap, and needs no Bazel:
# it runs the steps that bazel/proofs.bzl runs. What passes is the crate's own theorem, given the library's
# contracts. The library's own proofs are not checked here, and there is no verdict for a whole program.
set -euo pipefail
out=$(realpath -m "$1"); crate=$(realpath "$2"); name=$(basename "$crate")
cd "${RATTLE_DIR:?set RATTLE_DIR to the rattle folder of the bootstrapped checkout}"
export LC_ALL=C GLIBC_TUNABLES=glibc.malloc.top_pad=67108864:glibc.malloc.hugetlb=1:glibc.malloc.tcache_count=1000
rattle=$PWD/build/rattle threads=${THREADS:-8}
library=core,os,access,heap,global,alloc,std
mkdir -p "$out"

# The libraries of //bazel:logic, in its order, as `NAME FOLDER`.
libraries() {
  sed -En '/name = "(compiler_logic|stated_logic|logic)"/,/^\)/ s|.*"//(.*)": "(.*)",|\2 \1|p' bazel/BUILD.bazel |
    sed 's|antt:std$|antt/lib|; s|antt:native|antt/lib/native|; s|antt:text|antt/lib/native-text|; s|antt:reals|antt/lib/reals|; s|antt:|antt/port/|; s|logic/linux/table|build/call-table|'
}
logic=(--logic-hashes "$out/logic.hashes")
while read -r library_name folder; do logic+=(--logic "$library_name=$folder/src"); done < <(libraries)
[ -s "$out/logic.hashes" ] || libraries | while read -r library_name folder; do
  bash bazel/hash_library.sh "$library_name" "$folder/src" $(find -L "$folder/src" -name '*.antt' -printf '%P\n' | sort)
done > "$out/logic.hashes"

timed() { local start=$SECONDS; "${@:2}"; echo "$1: $((SECONDS - start)) s"; }

[ -e "$out/logic.done" ] || { timed "logic" "$rattle" logic --crate-name logic --threads "$threads" "${logic[@]}" --output "$out/logic"; touch "$out/logic.done"; }

# contracts NAME ROOT DEPTH DEPENDENCY...: the interface and the contracts of a crate.
contracts() {
  local crate_name=$1 root=$2 depth=$3 folder options=() antt=() file below; shift 3
  [ ! -e "$out/$crate_name.done" ] || return 0
  folder=$(dirname "$(dirname "$root")")
  for below; do options+=(--interface "$out/$below.rti" --codegen-interface "$out/$below.rtc"); done
  "$rattle" interface --crate-name "$crate_name" --library-crates $library "${options[@]}" --codegen-output "$out/$crate_name.rtc" --output "$out/$crate_name.rti" "$root"
  for below; do options+=(--contracts "$out/$below.contracts"); done
  while read -r file; do antt+=(--antt "$file=$folder/specs/$file"); done < <(cd "$folder/specs" 2>/dev/null && find . -name '*.antt' -printf '%P\n' | sort)
  while read -r file; do antt+=(--antt "Lemmas/$file=$folder/lemmas/$file"); done < <(cd "$folder/lemmas" 2>/dev/null && find . -name '*.antt' -printf '%P\n' | sort)
  while read -r file; do antt+=(--antt "../proofs/$file=$folder/proofs/$file"); done < <(cd "$folder/proofs" 2>/dev/null && find Impls.antt Impls -name '*.antt' 2>/dev/null | sort)
  timed "contracts of $crate_name" "$rattle" contracts --crate-name "$crate_name" --library-crates $library --threads "$threads" "${logic[@]}" \
    --checked-logic "$out/logic" ${depth:+--max-type-depth $depth} "${options[@]}" "${antt[@]}" --untracked --output "$out/$crate_name.contracts" "$root"
  touch "$out/$crate_name.done"
}
contracts core library/core/src/lib.rt 2
contracts os library/os/src/lib.rt 1 core
contracts access library/access/src/lib.rt 0 core os
contracts heap library/heap/src/lib.rt 4 core access os
contracts global library/global/src/lib.rt "" core
contracts alloc library/alloc/src/lib.rt 6 core global
contracts std library/std/src/lib.rt 9 core access alloc global heap os

options=() files=()
for below in core access alloc global heap os std; do options+=(--interface "$out/$below.rti" --codegen-interface "$out/$below.rtc" --contracts "$out/$below.contracts"); done
while read -r file; do files+=(--spec "$file=$crate/specs/$file"); done < <(cd "$crate/specs" && find . -name '*.antt' -printf '%P\n' | sort)
while read -r file; do files+=(--antt "$file=$crate/proofs/$file"); done < <(cd "$crate/proofs" && find . -name '*.antt' -printf '%P\n' | sort)
rm -rf "$out/$name.theorem" "$out/$name.theorem.cache"
timed "theorem of $name" "$rattle" theorem --crate-name "$name" --threads "$threads" "${logic[@]}" --checked-logic "$out/logic" \
  "${options[@]}" "${files[@]}" --untracked ${TRIAL:+--trial} --output "$out/$name.theorem" "$crate/src/lib.rt"
ls -la "$out/$name.theorem"
