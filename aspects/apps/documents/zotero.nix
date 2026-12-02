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
  chrome =
    if palette == null then
      null
    else
      pkgs.writeText "zotero-userChrome.css" (
        builtins.replaceStrings (map (role: "@${role}@") roles) (map (role: palette.${role}) roles) (
          builtins.readFile ./resources/zotero-userChrome.css
        )
      );
in
# Zotero's library, profile and prefs.js are user-owned. The seed only merges a
# marked chrome block and a managed default in user.js for an existing profile;
# an explicit user preference wins and no profile is created here.
{
  home.activation.seedZoteroUi = lib.mkIf (palette != null) (
    lib.hm.dag.entryAfter [ "writeBoundary" ] ''
      ${pkgs.python3}/bin/python3 ${./resources}/seed-zotero-ui.py ${chrome}
    ''
  );
}
