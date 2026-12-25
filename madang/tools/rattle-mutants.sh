#!/usr/bin/env bash
# rattle-mutants.sh PROVED OUT LEDGER_CORE: rattle-prove.sh has to refuse every broken variant that proof_mutants.py writes.
# PROVED is the folder of an earlier rattle-prove.sh, whose library contracts are reused.
set -euo pipefail
tools=$(cd "$(dirname "$0")" && pwd) proved=$(realpath "$1") out=$(realpath -m "$2")
python3 -I "$tools/proof_mutants.py" "$3" "$out/variants"
one() {
    local work=$out/work/$1 file
    mkdir -p "$work"
    for file in "$proved"/*; do [[ $file == */ledger_core* ]] || ln -s "$file" "$work/"; done
    if THREADS=3 "$tools/rattle-prove.sh" "$work" "$out/variants/$1/ledger_core" > "$work/log" 2>&1; then
        echo "ACCEPTED $1"
    elif grep -q "has goals that its tactic doesn't prove" "$work/log"; then
        echo "refused $1"
    else
        echo "FAILED FOR ANOTHER REASON $1: $(tail -1 "$work/log")"
    fi
}
export -f one; export tools proved out
ls "$out/variants" | xargs -P 4 -I{} bash -c 'one {}' | sort | tee "$out/results"
! grep -qv '^refused ' "$out/results"
