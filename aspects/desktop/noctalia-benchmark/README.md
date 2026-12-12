# noctalia-benchmark

Collects idle desktop measurements for the desktop session, so a change can be
compared against an earlier generation with one script instead of ad-hoc
`ps` output.

The `desktop-benchmark.service` user unit is `WantedBy`
`graphical-session.target`. After each login it writes two JSON snapshots (90s
and 300s) under
`${XDG_STATE_HOME:-~/.local/state}/noctalia-bench/`:

```
<session>-<timestamp>-early.json
<session>-<timestamp>-idle.json
```

Fields: session name, user-slice and `noctalia.service` memory, compositor /
Noctalia / fcitx5 / XWayland / clipboard-bridge / polkit-agent RSS, running
user-service count and the current `nvidia-smi` line. Every field is
best-effort; a missing tool yields 0 or an empty string rather than a failed
unit.

Both snapshots also carry cumulative counters, so the pair measures the idle
path instead of guessing at it:

| Field | Meaning |
|---|---|
| `system_forks` | `/proc/stat` `processes`: cumulative fork/exec count |
| `system_ctxt` | `/proc/stat` `ctxt`: cumulative context switches |
| `system_intr` | `/proc/stat` `intr`: cumulative interrupts |
| `processes.<key>.cpu_ticks` | `utime+stime` of every matching process |
| `processes.<key>.ctxt_switches` | all-thread voluntary+nonvoluntary switches |

The delta between the `early` and `idle` snapshot is the rate over the 210 s
between them, e.g. `jq -s '.[0] as $a | .[1] as $b | {forks_per_s:
(($b.system_forks - $a.system_forks) / 210), ctxt_per_s: (($b.system_ctxt -
$a.system_ctxt) / 210)}' <early>.json <idle>.json`. `--snapshot-once` writes a
single snapshot and exits for manual comparison.

Removal: delete this feature and its include from the three session aspects;
the collected JSON under the state directory is user data and is not removed.
