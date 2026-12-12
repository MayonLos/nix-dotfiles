# Command-line shell

Provides the Zsh command-line environment and related tools. Inputs are `user.appearance` for theme data, `user.secretExports` for runtime secret export names, and the host's SOPS paths; it also includes the shared `workspace-task` command.

Outputs include Zsh, Starship, zoxide, Atuin, fzf/fzf-tab, Git/delta/lazygit, direnv, tmux, yazi, Nix index, and system information tools, together with shell aliases, completion, key bindings, and CLI theme files. `sqlite`, `usql`, `yq-go`, `xh`, `hurl`, `hyperfine`, `nix-tree`, `nix-search-tv`, `carapace`, `glow`, `presenterm`, and the kernel's `perf` are installed as packages; Carapace and Nix Search TV shell initialization is not enabled, and `glow` uses the existing One Dark style. Secrets are read from their runtime files and exported by the shell; secret values are not embedded in generated configuration. The host provider installs its shell support once per host.

Interactive startup is cached instead of rebuilt per shell. `zsh.nix` installs one guarded `compinit`: the full security audit runs only when `.zcompdump` is missing, owned by another account, or older than a profile/plugin directory that supplies completions; otherwise `compinit -C` loads the zcompiled dump. `host.nix` disables the NixOS-level `/etc/zshrc` compinit so the audit and dump are not done twice. Home Manager's `eval "$(tool init zsh)"` blocks for starship, zoxide, atuin, direnv and fzf are replaced by scripts rendered once at build time (`zsh-integrations`) and sourced from there; syntax highlighting and fzf-tab are sourced from zcompiled copies of their packages. `resources/startup-measure.sh` reports min/median/p90 for `zsh -i -c exit`; it is a comparison tool, not a check, because wall-clock thresholds are noisy on a shared machine. The first shell after a rebuild is slower because it rebuilds the dump.

`default.nix`, `contract.nix`, `checks.nix`, and the directly imported shell modules are owned by this feature. `checks.nix` is a public test hook with signature `{ pkgs, lib, system, nixos, home, appearance }` (arguments are used as needed); other Nix files are private. `contract.nix` defines the `secretExports` and `flakePath` entity inputs used here.

Interactive comment parsing is enabled explicitly: zsh leaves `INTERACTIVE_COMMENTS` off in interactive shells, so a pasted block with an inline `#` note previously reached the command as extra arguments. Non-interactive zsh already parses comments. Arrow-key bindings from terminfo are skipped when the terminal entry provides none (`TERM=dumb`), and every `eza` listing alias uses the same icons, Git and long-ISO flags.

Removing the feature removes its shell selection, generated shell files, tools, and runtime exports on activation. It preserves shell history, Git repositories, credentials, Atuin history, project files, and user-owned configuration/data unless separately edited by the user.

`vim.nix` owns `~/.config/vim/vimrc`: built-in options on top of `defaults.vim`, with no plugins. Vim itself is installed by `system/maintenance`. It also hides the packaged `gvim.desktop`, which has no binary.

The shell uses a two-line Starship prompt: the first line shows the clock in
muted text, the directory in bold blue, Git branch/status/state (rebase/merge in
purple) and the Nix shell via `❄ impure`/`❄ pure` in cyan; the second line is
the failure status (`✘` + code) plus the blue `❯`. The right prompt still shows
duration only from three seconds; Zsh hides it when input needs the space. SSH
shows `@hostname`, actual UID 0 shows the root username. A cached sudo
credential does not add a root marker.

fzf and fzf-tab share a rounded frame with a ` fzf ` label, inline-right info,
a neutral selected background and a blue pointer. File (`Ctrl+t`) and directory
(`Alt+c`) pickers add 50%-height rounded previews with `files`/`directories`
labels; `Ctrl+/` toggles them. `Ctrl+r` remains Atuin. tmux-fzf uses the same
frame and starts with its preview hidden. No shell or Atuin history is migrated
or cleared.

tmux keeps `Ctrl+a`, vi copy mode, tmuxp layouts, resurrect and continuum.
The top status line contains session and window text; the active window has a
blue underline. `PREFIX`, `COPY` and `ZOOM` appear only while active, without
filled badges. It has no permanent clock or path. `allow-passthrough on` retains
Neovim OSC 11 background sync/restore; the status background inherits the
terminal default. The locked tmux drops background-color passthrough while a pane/client
redraw is pending. `tmux-package.nix` / `tmux-passthrough.patch` keeps these
OSC 11/111 background-color sequences, while preserving `on` visibility checks and suspended
client rejection. The native PTY check covers OSC 11 in the same write as an
alternate-screen redraw and suppression from a background window.
Underline-style support is declared for `xterm-kitty` and
`tmux-256color`. Smart-splits still routes `Ctrl+h/j/k/l`
and `Alt+h/j/k/l` between Neovim and tmux navigation/resize.

Yazi uses list + preview (`0:5:4`) with the parent path in its breadcrumb;
there is no full-border plugin. Below 100 terminal columns the preview folds
automatically; `!` toggles it at either width. A manual choice lasts through
reflow until the width crosses that threshold. The local
`resources/yazi-responsive.lua` hooks the locked Yazi `Tab.layout` before its
native split/reflow, retaining navigation, selections, Git, previewers and
trash. The pinned Glow plugin has a local adapter for Yazi 26's singular
`Command:arg` / `ya.preview_widget` APIs, uses the pane width and the shared
Glow style, and disables paging in a preview. DuckDB receives its required
setup call before CSV/TSV/JSON/Parquet previews. Its pure transition check and real Yazi startup run in the runtime check.

LazyGit's local `lazygit-package.nix` / `lazygit-title-focus.patch` separates
gocui's existing title and frame colors: the active title (including search)
is blue while every frame edge stays low contrast. Unfocused titles and their
selected tab labels use the normal foreground, without borrowing focus blue. Command-log and footer
chrome are hidden; native keyboard help is still available with `?`. Delta
uses the terminal background for unchanged/add/delete lines, keeping stronger
color only for word changes. Delta adds a blue boxed file header, an underlined
purple hunk header and OSC-8 hyperlinks around paths/line numbers. Bat defaults
to plain output; use `bat --style=full` or `delta --line-numbers --side-by-side`
for detailed review.

Fastfetch prints the NixOS logo in alternating blue/cyan, then a title line and
four sections under a blue `▎` rail: System (OS, host, kernel, uptime,
packages), Desktop (WM, shell, terminal, font, theme, icons, display), Hardware
(CPU, PCI-only GPU, memory, swap, disk, battery) and Network (Wi-Fi, local IP),
followed by the 16-colour strip. Labels use `fg`, values `brightFg`, and the
13-cell label column keeps the two-space separator aligned; GPU detection is
PCI-only so the NVIDIA driver is not woken. btop starts with CPU aggregate,
memory and processes, without disk,
GPU, battery, frequency, power or temperature readouts. `3` toggles the native
network panel, `p` cycles presets, and the local `v` key toggles individual
CPU threads. `btop-package.nix` / `btop-compact.patch` adds `show_cpu_cores`
(upstream default true; this feature selects false) and keeps the aggregate
graph, total and load average when rows are hidden. All local patches fail on
changed source anchors, so package upgrades require review. Themes, histories,
repositories, credentials and persisted sessions are preserved on removal;
these generated configurations retain their existing Home Manager writer.

`herdr` is selected independently by engineering-workbench. tmux continues to own
the existing general terminal sessions, shortcuts and tmuxp layouts; herdr adds
agent/project workspaces in a separate window. See [herdr](../herdr/README.md)
for its single configuration writer, desktop entry and Mango/Umbriel shortcut.
