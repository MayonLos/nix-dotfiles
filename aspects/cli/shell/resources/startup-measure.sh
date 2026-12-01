#!/usr/bin/env bash
# Measure interactive zsh startup in the current environment.
#
# Runs `zsh -i -c exit` and prints min/median/p90/max wall-clock milliseconds.
# This is a comparison tool, not a check: physical startup times are far too
# noisy on a shared machine for a wall-clock gate. Compare a before and after
# configuration in the same session, with the same ZDOTDIR/HOME and a warm
# shared cache; the first run after a rebuild is expected to be slower because
# it rebuilds the completion dump.
#
# Usage: startup-measure.sh [runs]    (default: 20, warmup: 3)
set -euo pipefail

runs=${1:-20}
warmup=3
samples=()

for ((i = 0; i < warmup; i++)); do
  zsh -i -c exit >/dev/null 2>&1 || true
done

for ((i = 0; i < runs; i++)); do
  start=${EPOCHREALTIME}
  zsh -i -c exit >/dev/null 2>&1 || true
  end=${EPOCHREALTIME}
  samples+=("$(( ${end/./} - ${start/./} ))")
done

printf '%s\n' "${samples[@]}" | sort -n | awk '
  { value[NR] = $1 }
  END {
    if (NR < 1) exit 1
    count = NR
    median = (count % 2) ? value[(count + 1) / 2] : (value[count / 2] + value[count / 2 + 1]) / 2
    p90 = value[int(count * 0.9 + 0.999)]
    printf "runs=%d  min=%.2f ms  median=%.2f ms  p90=%.2f ms  max=%.2f ms\n",
      count, value[1] / 1000, median / 1000, p90 / 1000, value[count] / 1000
  }'
