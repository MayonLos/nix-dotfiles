# mayon-doctor

Read-only health check for this host: NixOS generation vs booted generation,
failed systemd units, the desktop session services, disk, memory, battery,
thermal zones, load and this boot's journal errors. The binary lives in the
`tools` output of `pkgs.mayonTui`, so it is available wherever the toolbox is
installed.

```sh
mayon-doctor              # aligned one-line-per-check report
mayon-doctor --json       # one JSON object for scripts
mayon-doctor --watch      # refresh every 2 s (interactive terminal)
```

Exit status is `0` when everything is ok, `1` when at least one check warns and
`2` when at least one fails, so it can gate an update or a login hook. No check
writes configuration, state or systemd units. The checks are independent
read-only probes and run concurrently; the report keeps its fixed order.

Thresholds are defined in `src/lib.rs` and covered by `cargo test -p
mayon-doctor`:

| Check | Warn / fail |
| --- | --- |
| disk | >=90% / >=97% used |
| memory | >=90% used |
| battery | <=15% while discharging / — |
| thermal | >=85°C / >=95°C |
| load | 1 min load above 2× CPUs / — |
| journal | more than 300 error lines this boot / — |
| nixos | current != booted (reboot pending) or config older than 45 days / — |
| systemd | any failed system or user unit fails the check |

The `--json` shape is `{"version", "generated_at", "checks": [{name, status,
detail}], "summary", "exit_code"}`; `status` is `ok`/`warn`/`fail`/`info`.
Removing the crate and its line in `default.nix` removes the binary; there is no
user data to migrate.
