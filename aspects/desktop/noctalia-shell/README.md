# noctalia-shell

The single Noctalia v5 shell for the Mango session. It owns the shell
configuration, the palette, and the systemd user services that start the
shell and its companions from the compositor's session target.

## Inputs

`user.appearance` (One Dark palette, fonts, cursor, `reducedMotion`); the
upstream Noctalia package from 26.11 stable, overridden in `nix/pkgs.nix` to the upstream v5.7.0 tag (stable still ships 5.6.0).

## Outputs

| Path / unit | Writer |
|---|---|
| `~/.config/noctalia/config.toml` | `noctalia.nix` (Home Manager, TOML generated) |
| `~/.config/noctalia/palettes/one-dark.json` | `noctalia.nix` |
| `~/Pictures/Wallpapers/managed` | `noctalia.nix`; HM link to the appearance factory's 18-image link farm. The sibling `local/` directory is user data and is never written here. |
| `~/.local/share/noctalia/plugins/hideclients/{plugin.toml,indicator.luau}` | `noctalia.nix`; read-only local Noctalia plugin. |
| `noctalia.service` | `services.nix`; `Type=notify`, `WantedBy` the Mango session target |
| `polkit-gnome-authentication-agent-1.service` | `services.nix` |
| `clipboard-bridge.service` | `services.nix` + `clipboard-bridge.nix` |

The Mango Home Manager module imports `WAYLAND_DISPLAY`/`XDG_SESSION_TYPE`
into the user manager before starting the target, so one set of services
works for the session.

## Optimizations

- `shell.offline_mode = true` removes the shell's recurring HTTP (palette,
  weather, geolocation); `weather`, `calendar`, `location.auto_locate` and
  community templates are disabled.
- `screen_time_enabled = false`, telemetry off, clipboard history capped at 50.
- `shell.launch_apps_as_systemd_services = true`: apps opened from the launcher,
  control center or taskbar run as `systemd-run --user` services in `app.slice`.
  Without it they are plain children of `noctalia.service`, so a Home Manager
  switch that rewrites shell config restarts Noctalia and kills them.
- `system.monitor` samples only CPU and memory (2 s each). GPU, network and disk
  are 0: a zero interval disables that metric group entirely (no sampling, no
  wakeup), and nothing in the bar displays those stats. The Control Center
  System tab shows those panels as unavailable, the same trade-off already
  accepted for the GPU panels.
- Animations follow `palette.reducedMotion`.
- Bar remains 30px, One Dark palette v2; the same widgets serve the Mango
  session. It is a restrained glass strip: `background_opacity = 0.78` with the
  shell down-shadow, and Mango's `blur_layer` blurs only the `noctalia-bar-*`
  layer because the bar reserves its height (the optimized wallpaper cache is
  the correct backdrop there). `compositor_blur = true` is future-proofing: the
  pinned Mango has no ext-background-effect-v1, so the shell cannot publish a
  blur region. Floating panels use `transparency_mode = "soft"` (0.80 panel,
  0.88 cards), notifications and the OSD 0.90, all with the 1px neutral border;
  `glass` is not used because those surfaces cannot be blurred under Mango.
  The palette maps `on_surface`/`on_surface_variant` to
  the `brightFg`/`fg` text roles, workspace tags use `on_surface` (Noctalia
  dims unoccupied tags) with the focused tag using the `blue` token, and the
  clock shows `%m月%d日 %H:%M`. The active-window title keeps Noctalia's
  upstream 80/260 px length cap; those settings are pixel widths, not character
  counts.
- The shell `primary` is a 60/40 mix of `blue` and `fg` (the 0.4 ratio weights
  `fg`): Noctalia derives large
  fills (launcher selection, control-center tiles, sliders) from it, and the raw
  One Dark blue as a full tile is the high-saturation block the visual contract
  avoids. Focus rings and current-item markers use `secondary`, mapped to the
  shared `blue` token, and notification cards keep their neutral 1px border
  (`show_progress_bar = false`).
- OSD is anchored `bottom_center` (offset 48) so it cannot cover the top-right
  notification stack. The wallpaper panel browses `~/Pictures/Wallpapers`.
- The local `hideclients` plugin restores the pre-Noctalia minimized-window
  counter: an eye-off glyph plus the summed `hide_clients` count, hidden at
  zero in One Dark `muted`. It reads Mango's event stream (`mmsg watch
  all-monitors`, which pushes a snapshot after every arrange pass) instead of
  polling: one long-lived process replaces 86,400 spawns and JSON decodes per
  day, and the widget's update timer is only a 30 s retry for a refused
  stream. A shell wrapper reconnects `mmsg` if the compositor drops the IPC
  connection. Clicking restores the latest minimized client through
  `mmsg dispatch toggle_scratchpad`. The `mmsg`/`sleep` paths are substituted
  at build time instead of relying on the service PATH, and the widget stays
  hidden in sessions without that IPC.

## Checks

`checks.unified-noctalia-session` reads the generated config, palette and
templates; `checks.clipboard-bridge` builds the bridge script (shellcheck) and
exercises its no-op/cleanup paths; `checks.noctalia-config-schema` runs the pinned
`noctalia config validate` over the generated TOML so unknown, renamed or
mistyped settings fail the build, and `checks.hideclients-plugin` executes the
templated Luau entry against mocked host globals (aggregation, hide-at-zero,
click gate, refused-poll recovery).

## Removal

Delete this feature, its include from the Mango session aspect
(`desktop/mango-session/default.nix`), and the `noctalia-benchmark` include; the shell packages, config and the local plugin
disappear. Noctalia state (`~/.local/state/noctalia`) and cache are user data
and stay.
