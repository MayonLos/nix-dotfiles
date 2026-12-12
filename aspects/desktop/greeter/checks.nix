{
  pkgs,
  lib,
  nixos,
  appearance,
  ...
}:
let
  backend = nixos.nixDotfiles.greeterBackend;
  mix = import ../../../lib/color-mix.nix { inherit lib; };
  greeterPrimary = mix.mixHex appearance.blue appearance.fg 0.4;
in
if backend == "gtkgreet" then
  let
    greetd = nixos.services.greetd;
    command = greetd.settings.default_session.command;
    css = nixos.environment.etc."greetd/gtkgreet.css".text;
    sway = nixos.environment.etc."greetd/sway.conf".text;
    session = lib.removeSuffix "\n" nixos.environment.etc."greetd/environments".text;
    commandFile = pkgs.writeText "greetd-command.txt" command;
    cssFile = pkgs.writeText "gtkgreet.css" css;
    swayFile = pkgs.writeText "greetd-sway.conf" sway;
  in
  {
    greeter-tech = pkgs.runCommand "greeter-tech-check" { } ''
      test ${if greetd.enable then "1" else "0"} = 1
      test ${if greetd.greeterManagesPlymouth then "1" else "0"} = 0
      gtkgreet_bin=$(sed -n "s/^exec '\([^ ]*\/bin\/gtkgreet\) .*/\1/p" ${swayFile})
      test -n "$gtkgreet_bin"
      test -x "$gtkgreet_bin"
      test -x ${lib.getExe pkgs.sway}
      test -x ${lib.getExe' pkgs.sway "swaymsg"}
      test ${toString (builtins.stringLength session)} -lt 128
      test -x ${session}
      case ${session} in
        *' '*) echo "gtkgreet login command must be one path" >&2; exit 1 ;;
      esac
      grep -Fq 'XDG_SESSION_TYPE=wayland' ${session}
      grep -Fq 'XDG_CURRENT_DESKTOP=mango:wlroots' ${session}
      grep -Fq 'XDG_SESSION_DESKTOP=mango' ${session}
      grep -Fq 'exec ' ${session}
      grep -Fq '${lib.getExe pkgs.sway} --config /etc/greetd/sway.conf' ${commandFile}
      grep -Fq 'XCURSOR_THEME=${appearance.cursor.name}' ${commandFile}
      grep -Fq 'XCURSOR_SIZE=${toString appearance.cursor.size}' ${commandFile}
      grep -Fq '${pkgs.bibata-cursors}/share/icons' ${commandFile}
      test -f ${pkgs.bibata-cursors}/share/icons/${appearance.cursor.name}/cursors/left_ptr
      grep -Fq 'output eDP-1 scale 1.5' ${swayFile}
      grep -Fq -- '-l -s /etc/greetd/gtkgreet.css -c ${session}' ${swayFile}
      grep -Fq 'background-size: cover' ${cssFile}
      grep -Fq 'linear-gradient(to bottom' ${cssFile}
      grep -Fq 'font-size: 64px' ${cssFile}
      grep -Fq 'inset 0 1px 0' ${cssFile}
      grep -Fq 'transition: background-color' ${cssFile}
      grep -Fq 'button.suggested-action:hover' ${cssFile}
      grep -Fq '${appearance.fonts.sans}' ${cssFile}
      grep -Fq '${appearance.bg}' ${cssFile}
      wallpaper=$(sed -n 's/.*url("file:\/\/\(\/nix\/store\/[^"]*\)").*/\1/p' ${cssFile})
      test -n "$wallpaper"
      test -f "$wallpaper"
      touch "$out"
    '';
  }
else
  let
    greetd = nixos.services.greetd;
    command = greetd.settings.default_session.command;
    # Interpolated as a build input below, never read at evaluation time: the
    # previous `builtins.readFile greeterToml` was IFD and broke `nix flake
    # check` once `nix store gc` removed the generated file (and its .drv).
    greeterToml =
      nixos.systemd.tmpfiles.settings."10-noctalia-greeter"."/var/lib/noctalia-greeter/greeter.toml"."L+".argument;
  in
  {
    greeter-tech = pkgs.runCommand "greeter-tech-check" { } ''
      test ${if greetd.enable then "1" else "0"} = 1
      test ${if greetd.greeterManagesPlymouth then "1" else "0"} = 0
      test -x ${command}
      case ${command} in
        *noctalia-greeter-session*) ;;
        *) echo "greetd command is not Noctalia Greeter" >&2; exit 1 ;;
      esac
      test -f ${greeterToml}
      grep -Fq '[appearance.palette]' ${greeterToml}
      grep -Fq 'default = "Umbriel"' ${greeterToml}
      grep -Fq 'primary = "${greeterPrimary}"' ${greeterToml}
      grep -Fq 'secondary = "${appearance.blue}"' ${greeterToml}
      grep -Fq 'on_surface = "${appearance.brightFg}"' ${greeterToml}
      grep -Fq 'on_surface_variant = "${appearance.fg}"' ${greeterToml}
      grep -Fq 'scheme_selector_position = "hidden"' ${greeterToml}
      grep -Fq 'theme = "${appearance.cursor.name}"' ${greeterToml}
      grep -Fq 'layout = "us"' ${greeterToml}
      # Layering values from the active login screen; keep them pinned so a
      # future palette or appearance edit cannot silently flatten the panel.
      grep -Fq 'corner_radius_scale = 1.0' ${greeterToml}
      grep -Fq 'blur = 0.8' ${greeterToml}
      grep -Fq 'tint = 0.45' ${greeterToml}
      grep -Fq 'time_font_size = 56' ${greeterToml}
      grep -Fq 'date_font_size = 15' ${greeterToml}
      test ${if builtins.elem "greeter" (builtins.attrNames nixos.users.users) then "1" else "0"} = 1
      touch "$out"
    '';
  }
