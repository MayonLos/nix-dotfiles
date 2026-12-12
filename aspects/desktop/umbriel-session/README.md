# Umbriel session

Installs the Noctalia-family [Umbriel](https://docs.noctalia.dev/umbriel/)
Wayland compositor as an **additional** display-manager session. Mango stays
the default session (the greetd/Noctalia Greeter default selection and the
Mango keybind contract are unchanged); picking Umbriel in the login session
chooser starts it with its packaged configuration.

Inputs are the nixpkgs `programs.umbriel` module (26.11), the shared
`graphical-session-support` and `noctalia-shell` aspects, and the Noctalia
Greeter session list. Outputs are the `umbriel` compositor, its
`xdg-desktop-portal-umbriel` backend, and the `graphical-session.target`
participation used by the shared session services (Noctalia shell, fcitx5,
polkit agent and clipboard bridge).

Owned files are `default.nix`, `home.nix` and `host.nix`. `home.nix` generates
`~/.config/umbriel/config.toml` from the shared One Dark palette and host
display facts: eDP-1 at 2560×1600/165 Hz with **scale 1.5**, scrolling layout,
12 px gaps, 2 px border / 18 px radius, Mango-like focus/workspace/layout/
scratchpad keybinds, Noctalia IPC for launcher/clipboard/session/wallpaper and
media/brightness keys, and the Luciole chooser float rule. The file is checked
with `umbriel config validate` in `umbriel-session`; Mango's full 427-line bind
and 173-line window-rule contract is not ported yet, so the session remains an
evaluation path. Removing the aspect removes the extra session and the generated
config; Mango, user data and the Noctalia shell stay intact.
