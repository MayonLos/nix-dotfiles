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

Owned files are `default.nix` and `host.nix`. The compositor configuration is
the packaged upstream default for now; a Nix-generated `config.toml` and the
Mango keybind/window-rule port are follow-up work, so this session is an
evaluation path rather than a drop-in replacement. Removing the aspect removes
the extra session and leaves Mango, user data and the Noctalia shell intact.
