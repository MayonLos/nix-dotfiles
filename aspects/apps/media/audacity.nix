{ palette }:
{
  pkgs,
  lib,
  config,
  ...
}:

let
  hasPalette = palette != null;
  # Audacity 3.7 keeps its built-in themes in the binary and stores the choice
  # under /GUI/Theme. Its audacity.cfg is rewritten by the application, so only
  # a missing file is left alone and only a missing key is seeded: an existing
  # explicit theme (or a newer Audacity rename) is preserved.
  seed = ''
    if ! ${pkgs.python3}/bin/python3 ${./resources/seed-ini-theme.py} \
      --section GUI --key Theme --value dark \
      ${lib.escapeShellArg "${config.xdg.configHome}/audacity/audacity.cfg"}; then
      echo "warning: could not seed the Audacity dark theme" >&2
    fi
  '';
in
{
  home.packages = [ pkgs.audacity ];
  home.activation.seedAudacityTheme = lib.mkIf hasPalette (
    lib.hm.dag.entryAfter [ "writeBoundary" ] seed
  );
}
