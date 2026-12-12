# Greeter

greetd login screen with two selectable backends (`nixDotfiles.greeterBackend`):

- **`noctalia`** (default): Noctalia Greeter 1.7.2 (nixpkgs 26.11 ships 1.7.1; `nix/pkgs.nix` overrides the upstream tag). greetd starts
  `noctalia-greeter-session`, which brings its own wlroots compositor and
  renders the login UI. Sessions are discovered from the installed
  `share/wayland-sessions` entry (Umbriel), so the old
  `/etc/greetd/environments` list is not used. The generated
  `/var/lib/noctalia-greeter/greeter.toml` pins the One Dark palette, factory
  wallpaper, `eDP-1` output at 1.5 scale, US keyboard, cursor theme and Umbriel as
  the default session. The login screen layers a heavily blurred/tinted
  wallpaper (`blur = 0.8`, `tint = 0.45`), `corner_radius_scale = 1.0` and a
  56/15 px clock; these values are the visible login-screen hierarchy and are
  pinned by `greeter-tech`. `greeter-tech` also checks the greetd command, the
  generated TOML and the greetd user.
- **`gtkgreet`** (previous behaviour): a private sway compositor runs gtkgreet
  with a One Dark stylesheet and the 128-byte-safe `umbriel-login` script. This
  path remains for rollback; see the git history for the detailed notes on
  gtkgreet's clock/background/scale limitations. The rollback stylesheet now
  layers a vertical vignette gradient over the blurred wallpaper, an inset
  glass hairline on the panel, a larger clock and hover/focus transitions;
  `greeter-tech` pins those declarations for this backend. GTK3 does not offer
  configurable micro-interactions beyond CSS state transitions, and Noctalia
  Greeter exposes no panel/button animation keys, so both backends stay within
  their supported option surface.

Both backends keep `services.greetd.greeterManagesPlymouth = false`. `default.nix`
is public; `greeter.nix` (gtkgreet), `noctalia.nix` (Noctalia Greeter) and
`checks.nix` are private.

Removing the feature withdraws the greetd session, stylesheet/TOML and login
scripts. Accounts, credentials and user sessions stay; select another display
manager before removing it if the machine should still boot to a login screen.
