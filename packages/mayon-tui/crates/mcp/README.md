# mayon-mcp

Read-only [Model Context Protocol](https://modelcontextprotocol.io) server over
stdio. It exposes the Mayon host tools to an MCP client (for example DeepSeek
Harness): `mayon-doctor`, `mayon-git` and the non-interactive `mayon-tools`
subcommands. Every tool runs an installed Mayon binary directly with `--json`
and returns that JSON as MCP text content.

The binary is installed by the `tools` output of `pkgs.mayonTui` next to
`mayon-doctor`, `mayon-git` and `mayon-tools`, so all four are on `PATH`
together. The MCP server itself has no configuration file, no state and no
terminal UI.

```sh
cd packages/mayon-tui
cargo build -p mayon-mcp
./target/debug/mayon-mcp --help
```

## Client configuration

### DeepSeek Harness

Add one stdio entry to the MCP client bundle (`cordis.patch.yml`); tools then
appear as `mcp__mayon__mayon_doctor`, `mcp__mayon__mayon_git`, …:

```yaml
- id: mcp-mayon
  name: '@deepseek-ai/dsh-mcp-client'
  config:
    serverName: mayon
    transport: stdio
    command: mayon-mcp
    failOnStartupError: true
```

The DSH client prefers the stateless `2026-07-28` revision, probes stdio with
`server/discover`, and falls back to the initialization handshake when the
probe is answered with a plain JSON-RPC error — which is what this server does,
so the legacy session below is negotiated automatically. `toolCallTimeoutMs`
(60,000 by default) matches the server-side 60 s call limit.

### Generic MCP client

```json
{"mcpServers": {"mayon": {"command": "mayon-mcp"}}}
```

## Tools

All tools are read-only; the `inputSchema` advertised in `tools/list`, the
argument validation used by `tools/call` and the child `argv` all come from the
same `Tool`/`Param` table in `src/tools.rs`, so the list cannot drift from what
is accepted.

| Tool | Child command | Arguments |
| --- | --- | --- |
| `mayon_doctor` | `mayon-doctor --json` | none (`--watch` deliberately not exposed) |
| `mayon_git` | `mayon-git --json [--root DIR] [--depth N]` | `root` (path, optional), `depth` (0–32, optional) |
| `mayon_ports` | `mayon-tools ports --json` | none |
| `mayon_keys` | `mayon-tools keys list --json` | none |
| `mayon_docker` | `mayon-tools docker df --json` | none |

### JSON contracts

The server requires valid JSON on stdout and the top-level kind below. Exit
status `0/1/2` for `mayon-doctor` is treated as a produced report (warn/fail are
report states, not tool errors); every other tool accepts `0` only. A missing
binary, a timeout, a non-zero exit or unparsable/wrong-shaped JSON is a tool
error (`result.isError: true`) with a readable diagnostic — plain text output
is never forwarded as if it were data.

**`mayon_doctor`** — top-level JSON object:

```json
{"version": "0.1.0", "generated_at": 1796009725,
 "checks": [{"name": "disk", "status": "ok|warn|fail|info", "detail": "..."}],
 "summary": {"ok": 8, "warn": 0, "fail": 1, "info": 0}, "exit_code": 2}
```

**`mayon_git`** — top-level JSON object:

```json
{"repos": [{"path": ".", "branch": "main", "staged": 0, "unstaged": 2,
            "untracked": 1, "ahead": 1, "behind": 0,
            "last_commit_epoch": 1795944719, "subject": "...", "error": null}],
 "summary": {"repos": 1, "dirty": 1}}
```

**`mayon_keys`** — top-level JSON array; each item:

```json
{"mode": "default", "kind": "bind", "raw": "SUPER,F1,spawn,...",
 "chord": "Super+F1", "group": "应用", "description": "...", "conflict": false}
```

**`mayon_ports`** — top-level JSON array; each item is one listening socket.
Required fields: `protocol` (`"TCP"` or `"UDP"`), `address` (string), `port`
(integer 1–65535), `pid` (integer or null), `process` (string). Optional
additional fields: `command`, `user`, `age`, `cwd`, `docker`, `inode`,
`parent`, `uid`, `start_ticks` (the existing `ports` crate `Listener`
serialization). The array is sorted by port, then protocol, then address.
Fields are emitted complete (the CLI never applies the TUI's display
clipping), so only procfs permissions can mask process details. Extra fields
are allowed.

**`mayon_docker`** — top-level JSON object. Required shape: `docker` object
with `available` (bool), `error` (string or null), `containers`, `images`,
`volumes`, `build_cache` (arrays) and `space` object with `layers_size` and
`reclaimable` (numbers); plus `vm` object with `connections`, `rows` (arrays)
and `space` object with `actual` and `virtual` (numbers). Minimum item fields
for the companion CLI change (task-11):

```json
{"docker": {
   "available": true, "error": null,
   "containers": [{"id": "...", "name": "...", "state": "running",
                   "size": 123, "reclaim": 123, "blocked": null}],
   "images": [{"id": "...", "tags": ["nginx:latest"], "size": 123,
               "reclaim": 123, "blocked": null}],
   "volumes": [{"name": "data", "size": 123, "refs": 0,
                "reclaim": 123, "blocked": null}],
   "build_cache": [{"id": "...", "description": "...", "size": 123,
                    "reclaim": 123, "blocked": null}],
   "space": {"layers_size": 123, "reclaimable": 123}},
 "vm": {"connections": [{"uri": "qemu:///session", "status": "...",
                         "complete": true}],
        "rows": [{"uri": "...", "owner": "...", "kind": "磁盘",
                  "path": "/path", "actual": 123, "virtual": 456, "note": ""}],
        "space": {"actual": 123, "virtual": 456}}}
```

`size`, `reclaim`, `actual` and `virtual` are bytes; `blocked` is a short
reason why an item must not be cleaned, or null. Values may be null when the
underlying Docker/libvirt query did not report them. `space.reclaimable` is the
sum of the reclaim estimates of entries without a `blocked` reason (volumes
count because they are individually selectable, while Shared/InUse cache and
unknown sizes do not). A stopped Docker daemon is report data — exit `0` with
`available: false` and `error` set — while malformed arguments exit non-zero;
`--json` is only accepted for `df`.

## Protocol

- Transport: newline-delimited JSON-RPC 2.0 on stdin/stdout. One frame per
  line, no embedded newlines. stdout carries frames only; all logging goes to
  stderr. stdin EOF is a clean shutdown (the process exits 0).
- Revision: initialization handshake revisions `2025-11-25`, `2025-06-18`,
  `2025-03-26` and `2024-11-05`. The requested version is echoed when
  supported, otherwise `2025-11-25` is returned as required by the spec. The
  stateless `2026-07-28` revision is not implemented; dual-era clients detect
  that from the `server/discover` method-not-found error and fall back to
  `initialize`.
- Methods: `initialize` (negotiates `protocolVersion` and advertises
  `capabilities.tools.listChanged: false`), `notifications/initialized` (no
  response), `ping` (returns `{}`, allowed before initialization),
  `tools/list` and `tools/call`. Before `initialize`, requests other than
  `initialize`/`ping` are rejected with `-32600`.
- Errors: unknown method → `-32601`; unknown tool, malformed `tools/call`
  envelope (missing/non-string `name`, non-object `arguments`) or non-object
  `params` → `-32602`; malformed JSON → `-32700`; invalid request shape →
  `-32600`. Tool input-schema violations (unknown argument such as
  `mayon_doctor`'s `watch`, wrong type, out-of-range `depth`) are tool
  execution errors (`isError: true`), matching the MCP tools specification, so
  the model can correct the call.
- The server never sends JSON-RPC requests; a client response frame is ignored
  and logged.

## Read-only boundary

- No shell: every child is `std::process::Command` with a separate `argv`
  entry per argument; values are never concatenated or re-parsed. Path
  arguments reject empty values, NUL bytes and leading `-`, and `depth` is
  bounded to 0–32, so a value cannot smuggle in another option.
- Child stdin is `/dev/null` and stdout/stderr are pipes. A binary that ignores
  `--json` and tries to open a terminal therefore cannot start a TUI or read
  the MCP transport; it exits with an error that the server turns into
  `isError`.
- Each call is bounded by a 60 s deadline; on expiry the child is killed and
  reaped.
- No configuration, cache or state is written. The tools themselves
  (`mayon-doctor`, `mayon-git`, `mayon-tools ports|keys|docker df`) are
  documented as read-only; the server only inherits the environment
  (`HOME`/`XDG_CONFIG_HOME`/`DOCKER_HOST`, `PATH`) needed by those binaries and
  sets no variables.
- Binaries are resolved from `PATH`. Removing the toolbox makes every call
  return `isError` with a "not found / install the toolbox" diagnostic.

## Manual smoke test

Run on 2026-11-30 with the crate built at `target/debug/mayon-mcp` and the
installed binaries `mayon-doctor 0.1.0`, `mayon-git 0.1.0`, `mayon-tools 0.2.0`
(no TUI used). One session:

```sh
{
  printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"manual-smoke","version":"1"}}}'
  printf '%s\n' '{"jsonrpc":"2.0","method":"notifications/initialized"}'
  printf '%s\n' '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"mayon_doctor","arguments":{}}}'
} | mayon-mcp 2>/tmp/mayon-mcp.log | jq -c 'select(.id==2).result'
```

Observed (abridged):

| Call | Result |
| --- | --- |
| `initialize` | negotiated `2025-11-25`, `capabilities.tools.listChanged=false`, `serverInfo.name=mayon-mcp` |
| `mayon_doctor` | `isError: false`, `summary {"ok":8,"warn":0,"fail":1,"info":0}`, `exit_code 2` (thermal fail, 98 °C) — a fail report is still returned as data |
| `mayon_git` root=worktree, depth=0 | `isError: false`, `{"repos":1,"dirty":1}`, branch `work/mayon-tools` |
| `mayon_keys` | `isError: false`, 142 bindings, first `Super+F1` |
| `mayon_ports` | `isError: true` — installed `mayon-tools 0.2.0` has no `ports --json`; stderr `Error: Os { code: 6, kind: Uncategorized, message: "No such device or address" }` (the TUI cannot open a terminal, so nothing interactive started) |
| `mayon_docker` | `isError: true` — `unknown argument; use --help`; same companion CLI dependency |
| stdin EOF | server exited `0` |

The `mayon_ports` / `mayon_docker` rows above predate the companion
`crates/ports` / `crates/docker` `--json` change (task-11), which now implements
these contracts without a schema change; re-running the session with the
rebuilt `mayon-tools` exercises those two tools.

## Tests

```sh
cd packages/mayon-tui
cargo test -p mayon-mcp
cargo clippy -p mayon-mcp --all-targets -- -D warnings
cargo fmt -p mayon-mcp -- --check
```

The suite is hermetic: protocol framing, lifecycle, dispatch, every tool's
schema/argument/command construction and the `--json`/`isError` classification
run against mock executions and fixtures, so no Mayon binary — and in
particular no TUI or Docker/libvirt query — is started. The only processes the
tests run are `echo`/`sleep` for the timeout/exit-code plumbing and the built
`mayon-mcp` binary for the stdio integration test.

## Removal

Delete `crates/mcp`, its `members` entry in `packages/mayon-tui/Cargo.toml`, the
`"tools mayon-mcp"` pair in `packages/mayon-tui/default.nix`, the crate's row in
`packages/mayon-tui/README.md` and its mention in `docs/tools.md`. There is no
user data to migrate.
