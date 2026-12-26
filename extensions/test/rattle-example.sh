#!/usr/bin/env bash
# Stands in for the program `example` in a browser check, as platform/tools/rattle-program.sh does for `madang`. The checks
# give a program no environment, so its name is here.
RATTLE_PROGRAM=example exec "$(dirname "$0")/../platform/tools/rattle-program.sh" "$@"
