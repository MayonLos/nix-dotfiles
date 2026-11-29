# mayon-git

Read-only overview of the git repositories under one or more directories: one
aligned line per repository with its branch, dirty count, ahead/behind tracking
and last commit age. It answers "which repositories have uncommitted work, are
ahead or behind, or changed recently" without opening each one. The binary is
installed in the `tools` output of `pkgs.mayonTui`, next to the toolbox and
`mayon-doctor`.

```sh
mayon-git                                             # current directory, depth 3
mayon-git --root ~/Dev --root ~/nix-dotfiles          # several roots at once
mayon-git --root ~/Dev --depth 2                      # shallower walk
mayon-git --json | jq '.summary'                      # machine-readable
mayon-git --color always | less -R                    # force ANSI for a pager
mayon-git --fail-dirty || echo "uncommitted work"     # gate a script
```

## Output

```
PATH                          BRANCH                DIRTY  TRACKING  LAST
nix-dotfiles                  main                      0  ↑0 ↓0     3h ago
Dev/C++                       main                      2  —         5d ago

2 repos, 1 dirty
```

| Column | Meaning |
| --- | --- |
| `PATH` | Repository path relative to its root. With more than one root the root's directory name is prefixed (`Dev/C++`); the root itself is `.` for a single root and the directory name for multiple roots. |
| `BRANCH` | `branch.head`; `(detached)` for a detached HEAD and `—` when git could not report it. |
| `DIRTY` | Staged + unstaged + untracked entries. Unmerged/conflicted paths count once, as unstaged. |
| `TRACKING` | `↑ahead ↓behind` against the upstream; `—` when the branch has no upstream (unknown is not the same as `↑0 ↓0`). |
| `LAST` | Relative time of the last commit; `—` when the repository has no commits. |

Clean repositories are muted; a dirty count and a non-zero tracking pair are
yellow; a failed git call keeps its row and appends a red `! message`. Colors
are 24-bit ANSI built from the shared `mayon-ui` One Dark tokens (there is no
second palette), enabled only when stdout is a tty; `--color` overrides that and
`--json` is never colored. Paths and branches are clipped by terminal cells with
`mayon_ui::text::clip`, so Han characters and emoji never break alignment.

## Options

| Option | Default | Meaning |
| --- | --- | --- |
| `--root DIR` | `.` | Root to scan; repeatable. |
| `--depth N` | `3` | Directory levels below each root to scan. `0` checks only the roots themselves. |
| `--json` | off | Print one JSON object instead of the table. |
| `--color WHEN` | `auto` | `auto`, `always` or `never`. |
| `--fail-dirty` | off | Exit 1 when at least one repository is dirty. |
| `-h`, `--help` / `-V`, `--version` | | Usage and version. |

Discovery treats a `.git` directory **or** `.git` file as a repository root, so
worktrees and submodules are found; it still descends into a repository to find
nested repositories, but stops at `--depth`. It does not follow symlinked
directories and skips `target`, `node_modules`, `result*`, `.direnv`, `.venv`,
`venv`, `dist`, `build` and `.cache`. Duplicate repositories (repeated or
overlapping roots) are removed by canonical path and rows are sorted by display
path.

## JSON

`--json` prints the full values (never clipped) as one object:

```json
{"repos":[{"path":"nix-dotfiles","branch":"main","staged":0,"unstaged":2,
"untracked":1,"ahead":1,"behind":0,"last_commit_epoch":1795944719,
"subject":"rust: rebuild the TUI design system","error":null}],
"summary":{"repos":1,"dirty":1}}
```

| Field | Type | Meaning |
| --- | --- | --- |
| `path` | string | Same display path as the table. |
| `branch` | string \| null | Branch name, `(detached)`, or null when status failed. |
| `staged` | number | Entries changed in the index. |
| `unstaged` | number | Entries changed in the worktree (including unmerged paths, counted once). |
| `untracked` | number | Untracked entries. |
| `ahead` | number \| null | Commits ahead of upstream; null without an upstream. |
| `behind` | number \| null | Commits behind upstream; null without an upstream. |
| `last_commit_epoch` | number \| null | Committer timestamp in seconds; null without commits. |
| `subject` | string | Last commit subject. |
| `error` | string \| null | Non-fatal git failure for this row; null when the read succeeded. |
| `summary` | object | `{"repos": N, "dirty": M}` for the whole report. |

## Exit status

| Code | Meaning |
| --- | --- |
| `0` | Report written (dirty repositories are still status 0 by default). |
| `1` | At least one repository is dirty and `--fail-dirty` was given. |
| `64` | Invalid argument, or a root that is missing / not a directory. |
| `74` | The report could not be written to stdout (a closed pipe is not an error). |

A repository whose git call fails is a warning row, not a failed run; only
`--fail-dirty` inspects dirtiness.

## No configuration, no state, no writes

The tool has no config file, environment variable, cache or daemon. It runs two
read-only commands per repository (`git status --porcelain=v2 --branch
--untracked-files=normal` and `git log -1 --format=%ct%x00%s`) with
`GIT_OPTIONAL_LOCKS=0` so `git status` cannot refresh the index, and removes
inherited `GIT_DIR`/`GIT_WORK_TREE`-style variables so a scan cannot redirect
git to another repository. It never stages, commits, fetches or writes a
repository, and it keeps nothing between runs. `git` must be on `PATH`; when it
is missing or a repository cannot be read, that repository's row shows a warning
instead of aborting the report.

Removal: delete `crates/git`, its entry in the workspace `members` list, the
`"tools mayon-git"` pair in `default.nix`, this crate's row in
`packages/mayon-tui/README.md` and its line in `docs/tools.md`. There is no user
data to migrate.

## Tests

`cargo test -p mayon-git` is hermetic (no git process, no network): porcelain
v2 fixtures cover clean/dirty/ahead/behind/detached/untracked/unborn/renamed
output, temporary directory trees cover discovery, depth, noise skipping,
worktrees, symlinks, dedupe and multi-root display, and unit tests cover CJK
clipping, JSON escaping, the summary and the `--fail-dirty` exit status.

```sh
cd packages/mayon-tui
cargo test -p mayon-git
cargo clippy -p mayon-git --all-targets -- -D warnings
cargo fmt -p mayon-git -- --check
```

The binary depends on the internal `mayon-ui` crate for the palette tokens and
cell-safe clipping, and on `ratatui` only for the `Color` type that carries a
theme token; both are existing workspace dependencies, so no external package
or second palette is added.
