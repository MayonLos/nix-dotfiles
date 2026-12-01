#!/usr/bin/env bash
# Collect two idle snapshots per login. Never fails the unit: every field is
# best-effort so a missing compositor/tool only yields 0 or null.
#
# The snapshots are taken 90 s and 300 s after the session target starts. Both
# point-in-time fields and cumulative counters are recorded, so the pair can be
# differenced offline to measure the idle path instead of guessing at it:
#
#   system_forks   cumulative /proc/stat "processes": fork/exec rate
#   system_ctxt    cumulative /proc/stat "ctxt": context-switch rate
#   system_intr    cumulative /proc/stat "intr": interrupt rate
#   processes.*.cpu_ticks       cumulative utime+stime of the matched processes
#   processes.*.ctxt_switches   cumulative switches of all their threads
#
# The latter two exist because a change like replacing a 1 s polling plugin
# with an event stream shows up as a drop in fork/context-switch deltas, not in
# RSS.
set -uo pipefail

out_dir="${XDG_STATE_HOME:-$HOME/.local/state}/noctalia-bench"
mkdir -p "$out_dir"
session="${XDG_CURRENT_DESKTOP:-unknown}"
stamp="$(date +%Y%m%dT%H%M%S)"

rss_kb() {
  ps -eo rss=,comm= | awk -v pat="$1" '$2 ~ pat { s += $1 } END { print s + 0 }'
}

# /proc/<pid>/stat fields 14 and 15 are utime/stime in clock ticks.
cpu_ticks() {
  ps -eo pid=,comm= | awk -v pat="$1" '$2 ~ pat { print $1 }' |
    while IFS= read -r pid; do
      awk '{ print $14 + $15 }' "/proc/$pid/stat" 2>/dev/null || true
    done | awk '{ s += $1 } END { print s + 0 }'
}

# Sum the switch counters of every thread of every matching process; a
# multithreaded shell otherwise only reports its main thread.
ctxt_switches() {
  ps -eo pid=,comm= | awk -v pat="$1" '$2 ~ pat { print $1 }' |
    while IFS= read -r pid; do
      cat /proc/"$pid"/task/*/status 2>/dev/null || true
    done | awk '/^(voluntary|nonvoluntary)_ctxt_switches/ { s += $2 } END { print s + 0 }'
}

# Cumulative system counters from /proc/stat.
system_counter() {
  awk -v key="$1" '$1 == key { print $2; exit }' /proc/stat
}

mem_current() {
  local value=""
  value="$(timeout 5 systemctl --user show "$1" -p MemoryCurrent --value 2>/dev/null |
    awk 'NF && $1 != "[not" { print $1; exit }' || true)"
  if [ -n "$value" ]; then
    printf '%s' "$value"
  else
    printf null
  fi
}

collect() {
  local kind="$1"
  local out="$out_dir/${session}-${stamp}-${kind}.json"
  local iso slice_value
  iso="$(date -Is)"
  {
    printf '{\n'
    printf '  "session": "%s",\n' "$session"
    printf '  "kind": "%s",\n' "$kind"
    printf '  "timestamp": "%s",\n' "$iso"
    slice_value="$(timeout 5 systemctl show "user-$(id -u).slice" -p MemoryCurrent --value 2>/dev/null || true)"
    printf '  "user_slice_bytes": %s,\n' "${slice_value:-null}"
    printf '  "noctalia_unit_bytes": %s,\n' "$(mem_current noctalia.service)"
    printf '  "running_user_services": %s,\n' "$(timeout 5 systemctl --user list-units --type=service --state=running --no-legend --plain 2>/dev/null | wc -l)"
    printf '  "compositor_rss_kb": %s,\n' "$(rss_kb '^(mango|umbriel|Hyprland)$|^\.umbriel-wrappe$|^\.Hyprland-wrapp$')"
    printf '  "noctalia_rss_kb": %s,\n' "$(rss_kb '^\.noctalia-wrapp$|^noctalia$')"
    printf '  "fcitx5_rss_kb": %s,\n' "$(rss_kb '^\.fcitx5-wrapped$|^fcitx5$')"
    printf '  "xwayland_rss_kb": %s,\n' "$(rss_kb '^Xwayland$')"
    printf '  "clipboard_bridge_rss_kb": %s,\n' "$(rss_kb 'clipboard-bridg')"
    printf '  "polkit_agent_rss_kb": %s,\n' "$(rss_kb 'polkit-gnome')"
    printf '  "system_forks": %s,\n' "$(system_counter processes)"
    printf '  "system_ctxt": %s,\n' "$(system_counter ctxt)"
    printf '  "system_intr": %s,\n' "$(system_counter intr)"
    printf '  "processes": {'
    local sep=""
    local spec key pattern
    for spec in \
      "compositor:^(mango|umbriel|Hyprland)$" \
      "noctalia:^\.noctalia-wrapp$|^noctalia$" \
      "fcitx5:^\.fcitx5-wrapped$|^fcitx5$" \
      "xwayland:^Xwayland$" \
      "clipboard_bridge:clipboard-bridg" \
      "polkit_agent:polkit-gnome"; do
      key="${spec%%:*}"
      pattern="${spec#*:}"
      printf '%s\n    "%s": {"cpu_ticks": %s, "ctxt_switches": %s}' \
        "$sep" "$key" "$(cpu_ticks "$pattern")" "$(ctxt_switches "$pattern")"
      sep=","
    done
    printf '\n  },\n'
    printf '  "nvidia": "%s"\n' "$(timeout 5 nvidia-smi --query-gpu=memory.used,utilization.gpu --format=csv,noheader 2>/dev/null | head -1 || true)"
    printf '}\n'
  } >"$out.tmp" 2>/dev/null
  mv "$out.tmp" "$out" 2>/dev/null || true
}

# One snapshot and exit: used by checks and for manual diagnostics. The normal
# unit path keeps the 90 s / 300 s schedule below so the desktop has settled.
if [ "${1:-}" = "--snapshot-once" ]; then
  collect once
  exit 0
fi

sleep 90
collect early
sleep 210
collect idle
