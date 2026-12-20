#!/bin/bash
# usage: show file:line [n]
for a in "$@"; do f=${a%%:*}; l=${a##*:}; n=${N:-12}; echo "---- $a"; sed -n "${l},$((l+n))p" "$f" | cut -c1-200; done
