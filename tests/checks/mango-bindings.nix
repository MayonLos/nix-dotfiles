{
  lib,
  pkgs,
  home,
  ...
}:
let
  settings = home.wayland.windowManager.mango.settings;
  keyModes = settings.key_mode or { };
  modes = builtins.attrNames keyModes;
  # Collect every rendered bind table, including modes added by newer Mango
  # versions, so the audit cannot silently skip a new layer.
  lists = [
    {
      scope = "default";
      kind = "bind";
      rows = settings.bind or [ ];
    }
    {
      scope = "default";
      kind = "bindr";
      rows = settings.bindr or [ ];
    }
  ]
  ++ lib.concatMap (
    mode:
    lib.concatMap
      (
        kind:
        let
          rows = keyModes.${mode}.${kind} or null;
        in
        lib.optional (builtins.isList rows) {
          scope = mode;
          inherit kind;
          inherit rows;
        }
      )
      [
        "bind"
        "bindl"
        "bindr"
        "mousebind"
        "gesturebind"
      ]
  ) modes;
  metadata = pkgs.writeText "mango-bindings.json" (
    builtins.toJSON {
      inherit lists modes;
    }
  );
in
{
  # Mango only warns on unknown actions/chords and keeps running; this check
  # turns those warnings into a build failure and self-tests every rule first.
  mango-bind-contract =
    pkgs.runCommand "mango-bind-contract-check"
      {
        nativeBuildInputs = [ pkgs.python3 ];
        inherit metadata;
      }
      ''
        python3 ${./mango-bindings.py} "$metadata" | tee report.txt
        mkdir -p "$out"
        cp "$metadata" "$out/bindings.json"
        cp report.txt "$out/report.txt"
      '';
}
