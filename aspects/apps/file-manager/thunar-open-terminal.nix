{ config, pkgs }:

# One definition for the "Open Terminal Here" helper: the Thunar UCA command
# and the xfce4 terminal-emulator preference must invoke the same program.
let
  terminal = config.home.sessionVariables.TERMINAL;
in
pkgs.writeShellApplication {
  name = "thunar-open-terminal";
  runtimeInputs = [ pkgs.coreutils ];
  text = ''
    target="''${1:-$PWD}"
    if [ -d "$target" ]; then
      directory="$target"
    else
      directory="$(dirname -- "$target")"
    fi
    exec ${terminal} --directory="$directory"
  '';
}
