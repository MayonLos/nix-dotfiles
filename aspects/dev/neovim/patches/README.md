# Neovim patches and overrides

Every plugin patch, `postPatch` replacement and dependency override in this
feature is listed here with its guard and the check that re-tests it. Adding an
override without a row breaks the review trail; removing a row means deleting
the override. The wrapper is Nix-owned, so there is no in-editor update path:
never use `:Lazy`, `:TSInstall` or any runtime git/network install.

| # | Patch / override | Upstream location | Reason | Guard | Upgrade review |
|---|---|---|---|---|---|
| 1 | `patches/snacks-lsp-coroutine.patch` | Snacks picker LSP finder coroutine | LSP responses must enter the finder coroutine before its time-budget yield; a mixed-source picker otherwise yields through Neovim's callback boundary | patch application fails the build | `tests/picker_lsp.lua` (`neovim-ui`) + build |
| 2 | Snacks `image/init.lua` `--replace-fail` | mmdc health probe | Chromium/mmdc is not installed; report the disabled mermaid capability explicitly instead of claiming a missing tool | `--replace-fail` | build + `neovim-health` |
| 3 | Snacks `image/doc.lua` `--replace-fail` | mermaid doc rendering | same disabled mermaid capability; no renderer is installed | `--replace-fail` | build |
| 4 | Snacks `picker/core/{picker,finder,list}.lua` `--replace-fail` | picker resize/close callbacks | a resize or finder completion can reach a picker after it was closed and released; drop the stale callback | `--replace-fail` | `tests/panels_picker.lua` + `tests/picker_lsp.lua` (`neovim-ui`) |
| 5 | Snacks `dashboard.lua` `--replace-fail` | dashboard setup idempotence | a second setup must not clear the visible dashboard state | `--replace-fail` | `tests/interface.lua` (`neovim-ui`) |
| 6 | Snacks `queries/norg/images.scm` removal | norg document-image integration | the pinned grammar set has no norg parser; only the unsupported integration is disabled | `test -f` before `rm` | build |
| 7 | Rainbow-delimiters `health.lua` `--replace-fail` | health early return with no custom config | upstream returns before any report; Neovim treats an empty healthcheck report as a hard ERROR (verified again on 0.13), so the patch emits the default-config OK line | `--replace-fail` | build + `neovim-health` |
| 8 | CodeCompanion `dependencies = [ plenary-nvim ]` | plugin dependency graph | keep the runtime graph on the editor's stable LuaJIT/Plenary instead of introducing a second LuaJIT | nixpkgs override; build | `tests/ai.lua` (`neovim-completion`) |
| 9 | CodeCompanion-history `dependencies = [ plenary-nvim ]` + `doCheck = false` | plugin dependency graph and check | same single-Plenary rule; the upstream check does not apply to this wrapper | nixpkgs override; build | `tests/ai.lua` (`neovim-completion`) |
| 10 | `opencode-nvim` source override to upstream main `4851ae5` | plugin release | nixpkgs 1.0.2 targets OpenCode v1 and starts `opencode --port`; nixpkgs ships the v2.3.0 daemon CLI, so the pinned pair cannot connect. Main supports the v2 daemon API | nixpkgs override; build + plugin health | `neovim-health`; drop when nixpkgs packages a v2-compatible release |

Related non-patch pins:

- `nvim-treesitter` and every grammar/query come from nixpkgs `withPlugins`
  (`parsers.nix`); runtime-provided grammars are excluded there, not patched.
- `nvim-unwrapped` and `codecompanion-nvim` are plain 26.11 stable packages;
  version bumps are regular nixpkgs updates, not local patches.

Upgrade procedure: change `flake.lock` or the `nix/pkgs.nix` exception in its
own commit, run `nix build .#packages.x86_64-linux.neovim` so every guard
(patch apply or `--replace-fail`) fails first, update this table and the
affected test, then build the matching domain checks and finally run
`nix flake check --no-build --no-write-lock-file`.
