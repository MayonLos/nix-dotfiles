# Appearance data

This aspect defines the typed `appearance` input for host and user entities and publishes the current One Dark palette, font roles, cursor and icon theme identifiers, ANSI colors, and wallpaper assets. Selecting the data aspect alone installs no applications and starts no desktop session.

Inputs are ordinary palette assignments on `host.appearance` and `user.appearance`. The schema validates color fields, fonts, cursor settings, icon theme values, and the optional `reducedMotion` preference. The active system palette selects Inter 4.1, Noto Sans CJK SC, Maple Mono NF CN, WhiteSur-dark (the upstream blue-folder default), and Bibata-Modern-Ice at 24 px. Renderers consume only the values they need in their own feature.

Outputs are the shared data exports below. Palette data does not cross host/user scopes automatically.

Public exports: `onedark.nix`, `ansi.nix`, and `resources/wallpaper/` are public data/assets. The public package factory `resources/wallpaper/package.nix` accepts `{ pkgs, ... }` and returns `default`, `wallpapers` (named paths), and `directory` (a store link farm). It rotates the 18 original `wallpaper-001`–`018` assets (two JPEG, sixteen PNG), with `wallpaper-005.png` as both desktop and greeter default. User images remain supported through `~/Pictures/Wallpapers/local/`; no image is generated or fetched. `default.nix` and `contract.nix` are public entry points; other Nix files are private. `ONEDARK-LICENSE` records the palette source license.

Owned files are `contract.nix`, `default.nix`, the public data files, wallpaper factory/resources, and the license. Removing the aspect removes its schema declarations; it does not rewrite application settings or remove wallpaper/user data already copied elsewhere. Rendered configurations disappear only when their consuming features are also removed and a new generation is activated.

The factory does not create home directories. The shared Noctalia shell consumer (`aspects/desktop/noctalia-shell/noctalia.nix`) owns only the `~/Pictures/Wallpapers/managed` link; the sibling `local/` directory and its contents remain user-owned and survive feature removal. Noctalia's wallpaper panel browses `~/Pictures/Wallpapers`, one level above both directories.

## Palette consumers

`onedark.nix` is the only colour source. Every renderer below reads the `appearance` entity selected by the host or user and derives or substitutes its values from it; no renderer owns a second palette. The Qt render fixture and the runtime E2E suite repeat expected RGB values on purpose: they are assertions about rendered output, not renderers.

| Consumer | Derivation point | Status | Check |
|---|---|---|---|
| GTK3 (Thunar and GTK3 apps) | `aspects/desktop/session-support/gtk.nix` substitutes the `resources/gtk/gtk3.css` placeholders | derived | `gtk-qt-theme` |
| GTK4 / libadwaita | same factory, `resources/gtk/gtk4.css` | derived | `gtk-qt-theme` |
| GTK2 | `gtk.gtk2.extraConfig` roles in `gtk.nix` | derived | — |
| qt5ct / qt6ct / KDE apps | `qt.nix` QPalette seeds, `qt-style.nix` QSS and Prism manifest, `kde.nix` kdeglobals | derived | `gtk-qt-theme`, `application-portals-theme` |
| Noctalia shell (config, palette v2, terminal, bar, lock screen) | `noctalia-shell/noctalia.nix` maps every role; the focused workspace tag reads `palette.blue` | derived | `unified-noctalia-session` |
| Login greeter (gtkgreet CSS, Noctalia Greeter palette) | `greeter/greeter.nix`, `greeter/noctalia.nix` | derived | `greeter-tech` |
| Obsidian managed snippet | `documents/templates.nix` writes the `--vault-*`, `--color-*` and surface variables | derived | `documents-visual-config` |
| VS Code / Electron | `vscode/settings.nix` feeds `workbench.colorCustomizations` and token scopes; the syntax grammar comes from the upstream One Dark Pro extension | derived | `vscode-settings` |
| Neovim | `neovim/generated.nix` renders `mayon.generated.theme`; `config/colors/onedark.lua` only applies it | derived | `neovim-theme` |
| Rust TUIs (`mayon-tui`, `bilitui`) | `packages/mayon-tui/crates/ui/build.rs` reads `MAYON_TUI_PALETTE` or parses `onedark.nix` into `palette.rs` | derived | `mayon-tui`, `bilitui` |
| Firefox chrome | `firefox/default.nix` substitutes the shared placeholders into `resources/userChrome.css` | derived | `firefox-ui` |
| Thunderbird chrome | `communication/thunderbird.nix` substitutes `@role@` placeholders | derived | `communication-thunderbird-ui` |
| Umbriel compositor | `umbriel-session/home.nix` converts tokens to `#rrggbbaa` | derived | — |
| Kitty, tmux, bat, btop, zsh prompt, sysinfo, zathura, mpv, swayimg, PrismLauncher | each feature imports the entity palette; `ansi.nix` supplies the 16 terminal roles | derived | `visual-apps-config` and the owning feature checks |
| Qt render fixture (`session-support/resources/qt/check-render.cpp`) | hardcodes expected RGB to pin the generated QSS | n/a (assertion fixture) | `gtk-qt-theme` |
| Runtime E2E (`tests/runtime/support.py`) | parses `onedark.nix` at runtime; static values are only a fallback | n/a (assertion fixture) | runtime suite |

The only production literal this audit found was the Noctalia bar workspace `focused_color`, which duplicated `#61afef` at `aspects/desktop/noctalia-shell/noctalia.nix:347` (commit `1a42204`) instead of reading `palette.blue`. It now derives from the palette, while `unified-noctalia-session` keeps asserting the rendered `#61afef` value so mapping or palette drift fails loudly. No other renderer embeds a palette literal.
