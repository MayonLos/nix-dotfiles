{ palette }:
{
  pkgs,
  lib,
  config,
  ...
}:

let
  hasPalette = palette != null;
  roles = [
    "black"
    "bg"
    "deep"
    "surface"
    "selection"
    "border"
    "fg"
    "brightFg"
    "muted"
    "blue"
    "cyan"
    "green"
    "yellow"
    "orange"
    "red"
    "purple"
  ];
  hexToRgb =
    color:
    lib.concatMapStringsSep ", "
      (offset: toString (lib.fromHexString (builtins.substring offset 2 (builtins.substring 1 6 color))))
      [
        0
        2
        4
      ];
  theme =
    if hasPalette then
      pkgs.writeText "gimp-user-onedark.css" (
        lib.replaceStrings (map (role: "@${role}@") roles ++ [ "@blackRgb@" ]) (
          map (role: palette.${role}) roles ++ [ (hexToRgb palette.black) ]
        ) (builtins.readFile ./resources/gimp-user.css)
      )
    else
      null;
  # GIMP derives its per-user config directory from major.minor: 26.11 ships
  # 3.2.x and reads/rewrites GIMP/3.2/theme.css, while gimp.css is the
  # documented personal override that GIMP itself never rewrites. Deriving the
  # directory keeps the seed correct across minor bumps.
  gimpVersion = lib.versions.majorMinor pkgs.gimp.version;
  target = "${config.xdg.configHome}/GIMP/${gimpVersion}/gimp.css";
in
{
  home.activation.seedGimpTheme = lib.mkIf hasPalette (
    lib.hm.dag.entryAfter [ "writeBoundary" ] ''
      if ! ${pkgs.python3}/bin/python3 ${./resources}/seed-gimp-theme.py \
        ${theme} ${lib.escapeShellArg target}; then
        echo "warning: could not seed the GIMP One Dark theme" >&2
      fi
    ''
  );
}
