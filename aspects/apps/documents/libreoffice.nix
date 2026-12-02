{ palette }:
{
  pkgs,
  lib,
  config,
  ...
}:

let
  hasPalette = palette != null;
  # LibreOffice rewrites its user-profile registry on exit, so only a missing
  # property is seeded; the profile itself must already exist and any explicit
  # appearance or icon choice is preserved.
  target = "${config.xdg.configHome}/libreoffice/4/user/registrymodifications.xcu";
in
{
  home.activation.seedLibreOfficeAppearance = lib.mkIf hasPalette (
    lib.hm.dag.entryAfter [ "writeBoundary" ] ''
      if ! ${pkgs.python3}/bin/python3 ${./resources}/seed-lo-appearance.py ${lib.escapeShellArg target}; then
        echo "warning: could not seed the LibreOffice dark application colors" >&2
      fi
    ''
  );
}
