{ palette }:
{
  pkgs,
  lib,
  ...
}:

let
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
  css =
    if palette == null then
      null
    else
      pkgs.writeText "vesktop-quickcss.css" (
        builtins.replaceStrings (map (role: "@${role}@") (roles ++ [ "mono" ])) (
          map (role: palette.${role}) roles ++ [ palette.fonts.mono ]
        ) (builtins.readFile ./resources/vesktop-quickcss.css)
      );
in
# Vesktop's own settings and Vencord state are user-owned. The seed only adds
# one marked block to the existing QuickCSS file and skips uninitialized or
# QuickCSS-disabled profiles, so it never invents a profile or changes a choice.
{
  home.activation.seedVesktopTheme = lib.mkIf (palette != null) (
    lib.hm.dag.entryAfter [ "writeBoundary" ] ''
      ${pkgs.python3}/bin/python3 ${./resources}/seed-vesktop-ui.py ${css}
    ''
  );
}
