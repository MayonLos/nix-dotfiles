# mayon-net

Read-only local network diagnostics for this host, as an event-driven `mayon-ui`
TUI plus a stable `--json` report. It answers "what link am I on, which addresses
and default gateway do I have, which DNS servers does the resolver use, how
strong is the Wi-Fi signal, what is listening and how far away is the gateway"
without root, without writing anything and without touching the network unless
the user explicitly asks for a latency probe. The binary is installed in the
`tools` output of `pkgs.mayonTui`, next to the toolbox, `mayon-doctor` and
`mayon-git`.

```sh
mayon-net                              # interactive TUI
mayon-net --json | jq '.interfaces'    # machine-readable report
mayon-net --json --ports-json /tmp/ports.json   # offline / fixture listener data
```

## Probes

| Section | Source | Read-only |
| --- | --- | --- |
| links and addresses | `/sys/class/net/*` (`operstate`, `flags`, `address`, `wireless`, `type`), `/proc/net/fib_trie`, `/proc/net/if_inet6` | reads files |
| routes | `/proc/net/route`, `/proc/net/ipv6_route` | reads files |
| DNS | `/etc/resolv.conf` (`nameserver`, `search`/`domain`, `options`) | reads a file |
| Wi-Fi | `/proc/net/wireless` for the signal; optional `iw dev <if> link` for the SSID | reads a file, one local `iw` query |
| listening ports | `mayon-tools ports --json` (or `--ports-json PATH`) | one read-only command |
| gateway latency | `ping -c 1 -W 2 -n <gateway>`, only after pressing `p` | one bounded ICMP echo |

Nothing at startup sends a packet: the latency probe is the only network
activity, it runs exactly when the user presses `p`, and it is bounded twice
(`-c 1 -W 2` per packet and a 5 s process cap). `--json` never pings.

Link kinds are derived from the ARPHRD type and the `wireless` marker:
`loopback`, `wifi`, `ethernet` and `other` (tun/bridge/…). IPv4 addresses are
mapped to their interface by longest-prefix match against the connected routes,
then printed as `address/prefix` exactly like `ip addr`; the loopback address
works even on hosts whose `/proc/net/route` does not export the local table.
IPv6 addresses come from `/proc/net/if_inet6`. Nothing here changes an
interface, a route, a resolver file or a firewall rule, and no probe needs root.

## TUI

The TUI reuses the shared One Dark `mayon-ui` shell: frameless sections with a
title row and a thin rule, focus ink from the palette, no background fill, no
custom colors, minimum size 72 × 18, redraw only when something changed and only
while the terminal has focus. Two pages:

```
1 概览    links and addresses, default routes, DNS, Wi-Fi, latency
2 端口    listening sockets from mayon-tools, one row per listener
```

| Key | Action |
| --- | --- |
| `1`, `2`, `Tab`, `Shift+Tab` | switch page |
| `j` / `k`, `↑` / `↓`, wheel | move the port selection |
| `PgUp` / `PgDn`, `Home` / `End` | fast selection movement |
| `Enter` | open the selected listener detail |
| `p` | probe the default gateway once (bounded `ping -c 1`) |
| `r` | re-read links, routes, DNS, Wi-Fi and listeners |
| `?` | help overlay |
| `q` / `Esc` (Ctrl+C) | quit; an overlay closes first |

The overview shows one line per link (`●` up / `○` down, kind, addresses, and for
Wi-Fi the dBm signal with a `好/一般/弱` word plus `SSID`), the default gateway
with `按 p 探测延迟` / `探测中…` / `延迟 N ms` / a red `×` failure, the resolver
servers and search domains. Missing sources are warnings on screen, not crashes:
if `iw` is absent the Wi-Fi row shows `SSID —（需要 iw）`; if `mayon-tools`
cannot be executed the port page says `监听端口不可用` with the Chinese reason and
`r` retries.

## JSON

`--json` prints one object (pretty-printed) and exits; there is no TUI and no
packet is sent. The shape is stable and every nullable field is present as
`null` instead of disappearing.

```json
{
  "version": "0.1.0",
  "hostname": "nixos-btw",
  "generated_at": 1796014908,
  "interfaces": [
    {
      "name": "wlp0s20f3",
      "kind": "wifi",
      "up": true,
      "state": "up",
      "mac": "dc:97:ba:f3:54:e9",
      "addresses": ["100.92.169.235/16", "fe80::195:2ec4:cf2f:d607/64"],
      "wifi": {"ssid": null, "signal_dbm": -52, "link_quality": 58,
               "error": "未找到命令 iw（请确认它在 PATH 中）"}
    }
  ],
  "routes": [{"family": "ipv4", "gateway": "100.92.0.1", "interface": "wlp0s20f3"}],
  "dns": {"path": "/etc/resolv.conf", "nameservers": ["127.0.0.53"],
          "search": ["."], "options": ["edns0", "trust-ad"], "error": null},
  "ports": {"available": true, "source": "mayon-tools ports --json", "total": 28,
            "listeners": [{"protocol": "TCP", "address": "127.0.0.1", "port": 22,
                           "pid": null, "process": "系统", "user": "系统",
                           "command": "系统 / 不可见", "docker": null}],
            "error": null},
  "warnings": []
}
```

| Field | Type | Meaning |
| --- | --- | --- |
| `version` | string | Crate version of the report. |
| `hostname` | string \| null | Kernel hostname (`/proc/sys/kernel/hostname`). |
| `generated_at` | number | Unix epoch seconds when the snapshot was captured. |
| `interfaces[].name` | string | Interface name. |
| `interfaces[].kind` | string | `loopback`, `wifi`, `ethernet` or `other`. |
| `interfaces[].up` | boolean | `IFF_UP`; loopback stays `true` even though its `operstate` is `unknown`. |
| `interfaces[].state` | string | Raw `operstate`. |
| `interfaces[].mac` | string \| null | MAC address, `null` when the link has none (tun). |
| `interfaces[].addresses` | array | `address/prefix`, IPv4 first, then IPv6 (global before link-local). |
| `interfaces[].wifi` | object \| null | Only for `wifi` links: `ssid`, `signal_dbm`, `link_quality`, `error`. |
| `routes[]` | array | Default routes only: `family` (`ipv4`/`ipv6`), `gateway` (null for an on-link default), `interface`. |
| `dns.nameservers` / `search` / `options` | array | Values from `/etc/resolv.conf`. |
| `dns.error` | string \| null | Read error; the arrays are empty when it is set. |
| `ports.available` | boolean | Whether the listener summary could be read. |
| `ports.source` | string | `mayon-tools ports --json` or the `--ports-json` path. |
| `ports.total` / `listeners` | number / array | Sorted by port; each listener has `protocol`, `address`, `port`, `pid`, `process`, `user`, `command`, `docker`. |
| `ports.error` | string \| null | Chinese explanation when `available` is false. |
| `warnings` | array | Non-fatal read problems (`/proc` or `/sys` unavailable, …). |

Wi-Fi `error` values name the missing command in Chinese (or the `iw` failure);
`ports.error` does the same for `mayon-tools`. A broken optional source does not
change the exit status.

## Options

| Option | Default | Meaning |
| --- | --- | --- |
| `--json` | off | Print the JSON report instead of opening the TUI; never pings. |
| `--proc-root DIR` | `/proc` | `/proc` root, for fixtures and offline hosts. |
| `--sys-root DIR` | `/sys` | `/sys` root, for fixtures and offline hosts. |
| `--resolv-conf PATH` | `/etc/resolv.conf` | Resolver configuration file. |
| `--ports-json PATH` | off | Read an existing `mayon-tools ports --json` document instead of running the command. |
| `-h`, `--help` / `-V`, `--version` | | Usage and version. |

Both `--opt value` and `--opt=value` are accepted. The path options exist so the
unit tests and offline machines can point the probes at a fixture tree; the real
host uses the defaults.

## Exit status

| Code | Meaning |
| --- | --- |
| `0` | Report written, or the TUI left cleanly (degraded probes still exit 0). |
| `64` | Invalid argument, or the TUI was invoked without an interactive terminal. |
| `74` | The terminal or stdout failed (a closed pipe is not an error). |

## No configuration, no state, no writes

The tool has no config file, environment variable, cache, daemon or log. It never
writes to `/proc`, `/sys`, `/etc`, a repository or a home directory, keeps
nothing between runs and needs no privileges. `--json` is the script face and
stays offline; only `p` in the TUI sends one ICMP echo, and only to the default
gateway that was already in the report.

Removal: delete `crates/net`, its entry in the workspace `members` list, the
`"tools mayon-net"` pair in `default.nix`, and any documentation row that names
the binary (the workspace README and `docs/tools.md`). There is no user data to
migrate.

## Tests

`cargo test -p mayon-net` is hermetic: it never reads the real `/proc`, never
runs `mayon-tools`, `iw` or `ping`, and never touches the network. Temporary
`/proc` + `/sys` trees and fake resolv.conf/ports JSON cover the parsers and the
full snapshot; an in-memory `Runner` supplies `iw`, `mayon-tools` and `ping`
output and records the exact arguments, so the tests assert the ping bound and
that startup never pings. TUI tests draw on Ratatui's `TestBackend` at 72 × 18
and wider, assert the frameless sections and that no cell paints a background,
and cover page switching, detail/help overlays, the degraded Chinese states and
the "terminal too small" hint.

```sh
cd packages/mayon-tui
cargo test -p mayon-net
cargo clippy -p mayon-net --all-targets -- -D warnings
cargo fmt -p mayon-net -- --check
```

The crate depends only on existing workspace packages: `mayon-ui` for the One
Dark design system and terminal lifecycle, `ratatui`/`crossterm` for the TUI,
`tokio`/`futures-util` for the event loop and background probes, `serde`/
`serde_json` for the report, and `chrono` for the capture clock. No new palette
or external crate is embedded.
