#!/bin/bash
# rattle-check.sh [-v] [--workspace DIR] [CRATE]...: a front-end check of our crates as Rattle. `--help` says more.
exec python3 -I -B "$(dirname "$0")/rattle-check/check.py" "$@"
