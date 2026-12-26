#!/usr/bin/env bash
# The same as rattle-example.sh for `approval_program`.
RATTLE_PROGRAM=approval_program exec "$(dirname "$0")/../platform/tools/rattle-program.sh" "$@"
