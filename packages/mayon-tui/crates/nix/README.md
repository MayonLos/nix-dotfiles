# mayon-nix

Read-only NixOS overview: the current, boot-default and booted generations, the
system and Home Manager generation lists, GC roots with a reachable store size
estimate, and the inputs locked in the repository `flake.lock`. The binary is
installed in the `tools` output of `pkgs.mayonTui` next to the toolbox,
`mayon-doctor` and `mayon-git`.

```sh
mayon-nix                          # interactive TUI
mayon-nix --json | jq .system.current
mayon-nix --json --flake-lock ~/nix-dotfiles/flake.lock
mayon-nix --system-profiles /tmp/fixture/profiles --json   # test fixtures
```

The tool is read-only in the strict sense: it only reads symlinks, the EFI
bootloader variables and `flake.lock`, and the only process it ever starts is
`nix path-info` (querying store metadata). It never runs `nixos-rebuild`,
`nix-collect-garbage`, `switch`, `delete` or any other mutating command, and it
writes no configuration, cache, state or lock file.

The JSON report runs its two `nix path-info` probes (generation closure
sizes and the GC-root reachable-store union) concurrently, so it costs about
the slower probe instead of their sum. The TUI starts the same probes as
background jobs, keeping the first frame free of `nix` startup.

## TUI

| Key | Action |
| --- | --- |
| `1`, `2`, `3` | Overview, store, flake page |
| `Tab` / `Shift+Tab` | Next / previous page |
| `j` / `k`, `↑` / `↓` | Move the selection |
| `PgUp` / `PgDn`, `Home` / `End` | Jump |
| `Enter` | Detail overlay for the selected row (`j`/`k` scroll inside it) |
| `r` | Re-read generation links, EFI variables, GC roots and `flake.lock` |
| `?` | Help overlay |
| `q` / `Esc` | Quit; closes the detail/help overlay first |

The layout is the shared frameless `mayon-ui` shell: underlines tabs, `▎`
selection markers, One Dark tokens, no painted background, minimum 72 × 18. Two
summary rows sit above each page's table so the useful numbers stay visible at
narrow widths. The UI is event driven: it redraws only after a key event or a
background completion, not at a fixed frame rate; on focus loss the in-flight
`nix path-info` job is aborted and nothing is refreshed until focus returns.

### Pages

- **概览 (overview)** — current generation, bootloader default generation and
  booted generation in the header and summary rows, plus one table combining all
  `system-*-link` generations (newest first) and the Home Manager generations.
  Each row shows kind, generation number, creation date, closure size and
  `● 当前` / `◆ 默认` / `· 已启动` markers. On hosts that build Home Manager inside
  the NixOS generation (no `home-manager-*-link` links) the active environment
  pinned by `~/.local/state/home-manager/gcroots/current-home` is listed as one
  numberless current environment.
- **存储 (store)** — every GC root under `/nix/var/nix/gcroots` (`auto`, `named`
  like `current-system`/`booted-system`, and `per-user`) with its resolved store
  path, and a reachable store size estimate: the union closure of the GC root
  store paths is requested once with `nix path-info -r --size`, deduplicated and
  summed. This avoids the expensive `nix path-info --all`; it is an estimate of
  what a GC would keep, labelled as such, and the summary names the largest
  reachable path.
- **Flake** — the nearest `flake.lock` walking up from the working directory (or
  `--flake-lock`), listing top-level inputs with lock time, first 7 revision
  characters and source (`github owner/repo`). Detail shows the full revision.
  The lock is parsed, never evaluated; the flake is never fetched or built.

## Options

| Option | Default | Meaning |
| --- | --- | --- |
| `--json` | off | Print one stable JSON object instead of the TUI. |
| `--system-profiles DIR` | `/nix/var/nix/profiles` | Directory with `system-<N>-link` symlinks. |
| `--home-profiles DIR` | `~/.local/state/nix/profiles` | Directory with `home-manager-<N>-link` symlinks. |
| `--home-current PATH` | `~/.local/state/home-manager/gcroots/current-home` | Fallback current HM environment when no generation links exist. |
| `--gcroots DIR` | `/nix/var/nix/gcroots` | GC roots to list and probe. |
| `--efivars DIR` | `/sys/firmware/efi/efivars` | EFI variables read for the bootloader default generation. |
| `--current-system PATH` | `/run/current-system` | Link matched against the generation store paths. |
| `--booted-system PATH` | `/run/booted-system` | Booted system link, matched the same way. |
| `--flake-lock PATH` | nearest from cwd | Lock file to display. |
| `-h`, `--help` / `-V`, `--version` | | Usage and version. |

Every path option exists so tests and fixture runs can work off temporary
directories; real runs need none of them.

### Boot default generation

The default generation is not stored in the Nix profile. On systemd-boot it is
the EFI variable `LoaderEntryDefault`, otherwise the first entry of
`LoaderEntries`; both are UTF-16 strings naming `nixos-generation-<N>.conf`, and
world-readable even though `/boot` itself is `0700`. When the bootloader data is
not exposed (for example GRUB, or a non-EFI host) the boot default is reported as
unknown with a warning rather than guessed.

## JSON

`--json` prints one object on one line (no TUI, no color):

```json
{"version":"0.1.0","generated_at":1795945000,"hostname":"nixos-btw",
 "system":{"current":88,"boot_default":88,"booted":88,"generations":[
   {"kind":"system","number":88,"created":1795945000,
    "link":"/nix/var/nix/profiles/system-88-link",
    "store_path":"/nix/store/...-nixos-system-nixos-btw-...",
    "closure_size":60515721728,"current":true,"booted":true,"boot_default":true}]},
 "home_manager":{"current":null,"generations":[
   {"kind":"home-manager","number":null,"created":1791500000,
    "link":"/home/mayon/.local/state/home-manager/gcroots/current-home",
    "store_path":"/nix/store/...-home-manager-generation",
    "closure_size":null,"current":true,"booted":false,"boot_default":false}]},
 "store":{"gc_roots":[{"kind":"auto","name":"0xds…","target":"/nix/var/nix/profiles/system-88-link","store_path":"/nix/store/…"}],
   "reachable_bytes":65746655824,"reachable_paths":9821,"largest":[]},
 "flake":{"lock_path":"/home/mayon/nix-dotfiles/flake.lock","found":true,
   "version":7,"nodes":22,"inputs":[
     {"name":"nixpkgs","node":"nixpkgs_3","input_type":"github","owner":"NixOS",
      "repo":"nixpkgs","rev":"0dc498b…","rev7":"0dc498b","locked_at":1795370043,
      "url":"github:NixOS/nixpkgs"}]},
 "warnings":[]}
```

Stable field contract (null instead of omitted when a value is unavailable):

| Field | Meaning |
| --- | --- |
| `version` | Crate version that produced the report. |
| `generated_at` | Unix seconds at collection. |
| `hostname` | `/etc/hostname`, or null. |
| `system.current` / `system.booted` / `system.boot_default` | Generation numbers matched through `/run/current-system`, `/run/booted-system` and the bootloader; null when unknown. |
| `system.generations[]` | `kind` (`system`/`home-manager`), `number` (null for the numberless HM environment), `created` (symlink time), `link`, `store_path`, `closure_size`, `current`, `booted`, `boot_default`. Newest first. |
| `home_manager.current` | Current numbered HM generation, or null (integrated HM has no number). |
| `home_manager.generations[]` | Same shape as the system rows. |
| `store.gc_roots[]` | `kind` (`auto`/`named`/`per-user`), `name`, raw symlink `target`, resolved `store_path` (null outside the store). |
| `store.reachable_bytes` / `store.reachable_paths` | Union-closure estimate of the GC-root-reachable store; null when no nix probe could run. |
| `store.largest[]` | `{path, bytes}` for the ten largest individual paths in that closure. |
| `flake.lock_path` / `found` / `version` / `nodes` | Lock source, whether it parsed, schema version and node count. |
| `flake.inputs[]` | Top-level inputs: `name`, `node`, `input_type`, `owner`, `repo`, `rev`, `rev7`, `locked_at`, `url`. |
| `warnings[]` | Non-fatal read/probe problems (missing directory, unreadable lock, failed `nix path-info`). |

Exit status: `0` report written / TUI left cleanly, `64` invalid arguments or
an interactive TUI requested without a terminal (use `--json`), `74`
output/terminal error. A missing source
is a warning, never a failed run.

## Tests

```sh
cd packages/mayon-tui
cargo test -p mayon-nix
cargo clippy -p mayon-nix --all-targets -- -D warnings
cargo fmt -p mayon-nix -- --check
```

They are hermetic: every generation link, GC root, EFI variable and `flake.lock`
lives in a temporary directory injected through the path options, so no test
reads the real host. Unit tests cover generation-link and boot-entry parsing,
UTF-16 EFI payloads, closure-size line parsing, GC-root scanning, `flake.lock`
walking (including follows/path inputs), snapshot marking, the `--json` shape and
the TUI (page switching, selection bounds, detail/help overlays, minimum size,
canvas background). The integration test spawns the real binary with fixture
paths and checks the JSON contract and exit codes.

Fixture paths are outside `/nix/store`, and `nix path-info` is only asked about
store paths, so the test suite never starts `nix`. A real run degrades to
`closure_size: null` / `reachable_bytes: null` plus a warning if nix or the store
is unavailable.

Removal: delete `crates/nix`, its workspace `members` entry, the `"tools
mayon-nix"` pair in `default.nix`, this crate's row in
`packages/mayon-tui/README.md` and its line in `docs/tools.md`. There is no user
data to migrate and no configuration to clean up.
