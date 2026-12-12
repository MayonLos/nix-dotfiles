# Umbriel session

Installs the Noctalia-family [Umbriel](https://docs.noctalia.dev/umbriel/)
Wayland compositor as the host's display-manager session. It is the Noctalia
Greeter default selection and the only graphical session; the greetd option
may instead start the gtkgreet fallback with the `umbriel-login` wrapper.

Inputs are the nixpkgs `programs.umbriel` module (26.11), the shared
`graphical-session-support` and `noctalia-shell` aspects, and the Noctalia
Greeter session list. Outputs are the `umbriel` compositor, its
`xdg-desktop-portal-umbriel` backend, and the `graphical-session.target`
participation used by the shared session services (Noctalia shell, fcitx5,
polkit agent and clipboard bridge).

Owned files are `default.nix`, `home.nix` and `host.nix`. `home.nix` generates
`~/.config/umbriel/config.toml` from the shared One Dark palette and host
display facts: eDP-1 at 2560×1600/165 Hz with **scale 1.5**, scrolling layout,
12 px gaps, 2 px border / 18 px radius, focus/workspace/layout/scratchpad
keybinds, Noctalia IPC for launcher/clipboard/session/wallpaper and
media/brightness keys, and the Luciole chooser float rule. The same keybinds are
exported to `~/.config/keys-mayon/bindings.json` for `mayon-tools keys`. Both
files are checked with `umbriel config validate` and the `umbriel-session`
check. Removing the aspect removes the session and both generated files; user
data and the Noctalia shell stay intact.
