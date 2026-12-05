#!/bin/sh
set -eu
[ "$#" -eq 4 ]
printf '%s\n' "$#" "$@" > "${3%/*}/arguments"
