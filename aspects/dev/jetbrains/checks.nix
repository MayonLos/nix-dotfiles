{ pkgs, appearance, ... }:
let
  scheme = import ./scheme.nix {
    inherit pkgs;
    inherit (pkgs) lib;
    palette = appearance;
  };
  expected = pkgs.writeText "jetbrains-onedark-expected.json" (
    builtins.toJSON {
      inherit (scheme) values;
      palette = appearance;
    }
  );
in
{
  jetbrains-onedark-scheme =
    pkgs.runCommand "jetbrains-onedark-scheme-check"
      {
        nativeBuildInputs = [ pkgs.python3 ];
      }
      ''
        cp ${scheme.file} OneDarkMayon.icls
        python3 ${./resources/check-scheme.py} OneDarkMayon.icls ${expected}
        cp ${scheme.file} "$out"
      '';

  jetbrains-colors-seed =
    pkgs.runCommand "jetbrains-colors-seed-check"
      {
        nativeBuildInputs = [ pkgs.python3 ];
      }
      ''
        cp ${./resources/seed-colors.py} seed-colors.py
        cp ${scheme.file} OneDarkMayon.icls
        python3 ${./resources/test-seed.py} seed-colors.py OneDarkMayon.icls
        touch "$out"
      '';
}
