{ palette }:
{
  pkgs,
  lib,
  config,
  ...
}:

let
  hasPalette = palette != null;
  # go-musicfox owns and may rewrite its TOML configuration; the seed only
  # replaces the documented stock NetEase-red accent, so an explicit choice is
  # preserved and no missing config is created.
  target = "${config.xdg.configHome}/go-musicfox/config.toml";
  seed = ''
    if ! ${pkgs.python3}/bin/python3 ${./resources}/seed-musicfox-theme.py \
      ${lib.escapeShellArg palette.blue} ${lib.escapeShellArg target}; then
      echo "warning: could not seed the Musicfox One Dark accent" >&2
    fi
  '';
in
{
  home.packages = [ pkgs.go-musicfox ];

  xdg.desktopEntries.musicfox = {
    name = "Musicfox";
    genericName = "网易云音乐";
    icon = "multimedia-player";
    exec = "${pkgs.kitty}/bin/kitty --class musicfox --title Musicfox ${pkgs.go-musicfox}/bin/musicfox";
    terminal = false;
    categories = [
      "Audio"
      "Music"
      "Player"
    ];
  };

  home.activation.seedMusicfoxTheme = lib.mkIf hasPalette (
    lib.hm.dag.entryAfter [ "writeBoundary" ] seed
  );
}
