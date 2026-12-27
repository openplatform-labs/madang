#!/usr/bin/env bash
# The same as rattle-example.sh for `manufacturing_program`.
RATTLE_PROGRAM=manufacturing_program exec "$(dirname "$0")/../platform/tools/rattle-program.sh" "$@"
