{ config, pkgs, ... }:
{
  home.packages = with pkgs; [
    qt6Packages.qt6ct
    brightnessctl
    ddcutil
    playerctl
    # Fine-grained card profiles for the shell-less desktop mixers.
    pavucontrol
  ];
}
