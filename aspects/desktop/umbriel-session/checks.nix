{
  pkgs,
  home,
  nixos,
  ...
}:
let
  umbriel = nixos.programs.umbriel.package;
  configToml = home.xdg.configFile."umbriel/config.toml".source;
  noctalia = home.systemd.user.services.noctalia;
  sessionPackages = nixos.services.displayManager.sessionPackages;
in
assert nixos.programs.umbriel.enable;
assert nixos.programs.xwayland.enable;
assert builtins.elem umbriel sessionPackages;
assert builtins.any (p: p.name == "mango-0.19.7") sessionPackages;
# The extra session must not steal the default login; greetd still starts the
# configured Noctalia Greeter, which discovers both wayland-sessions entries.
assert nixos.services.greetd.enable;
assert
  builtins.match ".*noctalia-greeter-session.*" nixos.services.greetd.settings.default_session.command
  != null;
# Shared session services attach to both session targets.
assert builtins.elem "mango-session.target" home.nixDotfiles.graphicalSessionTargets;
assert builtins.elem "graphical-session.target" home.nixDotfiles.graphicalSessionTargets;
assert builtins.elem "mango-session.target" noctalia.Install.WantedBy;
assert builtins.elem "graphical-session.target" noctalia.Install.WantedBy;
assert
  pkgs.lib.toList nixos.xdg.portal.config.umbriel."org.freedesktop.impl.portal.FileChooser"
  == [ "luciole;gtk" ];
{
  umbriel-session =
    pkgs.runCommand "umbriel-session-check"
      {
        nativeBuildInputs = [ pkgs.gnugrep ];
      }
      ''
        test -x ${umbriel}/bin/start-umbriel
        test -x ${umbriel}/bin/umbriel
        test -f ${umbriel}/share/wayland-sessions/umbriel.desktop
        grep -Fx 'Name=Umbriel' ${umbriel}/share/wayland-sessions/umbriel.desktop
        grep -F 'Exec=${umbriel}/bin/start-umbriel' ${umbriel}/share/wayland-sessions/umbriel.desktop
        test -f ${umbriel}/share/umbriel/config.toml
        test -f ${configToml}
        ${umbriel}/bin/umbriel config validate -c ${configToml}
        grep -Fx 'DBusName=org.freedesktop.impl.portal.desktop.umbriel' \
          ${nixos.programs.umbriel.portalPackage}/share/xdg-desktop-portal/portals/*.portal
        touch "$out"
      '';
}
