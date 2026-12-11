{ config, pkgs, ... }:
{
  home.packages = with pkgs; [
    qt6Packages.qt6ct
    # Legacy bundled-Qt 5 applications (MATLAB) still read the qt5ct palette
    # seeded in qt.nix; native nixpkgs GUI applications are Qt 6 on 26.11.
    libsForQt5.qt5ct
    brightnessctl
    ddcutil
    playerctl
    # Fine-grained card profiles for the shell-less desktop mixers.
    pavucontrol
  ];
}
