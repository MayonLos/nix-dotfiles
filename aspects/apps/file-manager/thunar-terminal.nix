{ config, pkgs, ... }:

let
  terminalLauncher = import ./thunar-open-terminal.nix { inherit config pkgs; };
in
{
  home.packages = [ terminalLauncher ];

  home.file.".config/xfce4/helpers.rc".text = ''
    TerminalEmulator=${terminalLauncher}/bin/thunar-open-terminal
  '';
}
