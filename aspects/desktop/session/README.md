# Desktop session

Shared desktop session wiring for the selected Wayland compositor. It bundles
the Noctalia shell, the per-login benchmark collector, screenshot/OCR tooling,
the Wayland/XWayland session environment, and the session support aspect that
provides input method, GTK/Qt and portal integration. It does **not** select or
start a compositor: the compositor session feature (for example
`desktop/umbriel-session`) contributes the compositor and its configuration and
includes this aspect through the `personal-desktop` bundle.

## Inputs and outputs

Inputs are `user.appearance` (palette, fonts, cursor, icon theme,
`reducedMotion`), host display/GPU facts, and the public
`nixDotfiles.graphicalSessionTargets` option from `desktop/session-support`.

Outputs are:

- `nixDotfiles.graphicalSessionTargets = [ "graphical-session.target" ]`, the
  single target every compositor session joins;
- the shared Noctalia configuration/palette, `noctalia.service`,
  `polkit-gnome-authentication-agent-1.service` and
  `clipboard-bridge.service` (state and runtime data stay under
  `~/.local/state/noctalia` and `~/.cache/noctalia`);
- the `desktop-benchmark` user service from `desktop/noctalia-benchmark`;
- screenshot/scroll capture via `mark-shot`, whole-screen capture and region
  capture through Noctalia IPC, OCR wrappers (`ocr-region`, `ocr-screen`) built
  on grim/slurp and the shared trimmed Tesseract build from `nix/pkgs.nix`;
- `~/.local/share/applications/nvim.desktop`, `NIXOS_OZONE_WL=1`, the
  notification/clipboard/capture helper packages, and the `video` group for
  brightness access;
- host-side `services.speechd.enable = false`, which reclaims the text-to-speech
  voice data every nixpkgs Wayland session module pulls in by default.

`default.nix` is the public aspect entry. `host.nix` and `screenshot.nix` are
private implementation; the trimmed Tesseract build is shared from
`nix/pkgs.nix`. `checks.nix` is the explicit
public test hook (`unified-noctalia-session`, `noctalia-config-schema`,
`clipboard-bridge`).

## Removing this feature

Drop the `interactive-session` bundle/include: the shell, its session services,
the screenshot/OCR tools and the session target contribution disappear together
with the compositor session that consumes them. User state under
`~/.config/noctalia`, `~/.local/state/noctalia` and the `Pictures/Wallpapers`
link farm were already user data and are not removed.
