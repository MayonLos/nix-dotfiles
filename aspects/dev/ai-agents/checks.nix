{
  pkgs,
  home,
  ...
}:
let
  miyu = import ./miyu.nix { inherit pkgs; };
in
assert builtins.any (p: (p.pname or "") == "miyu") home.home.packages;
{
  miyu = pkgs.runCommand "miyu-check" { } ''
    test "$(${miyu}/bin/miyu --version)" = "miyu ${miyu.version}"
    ${miyu}/bin/miyu --help > help.txt
    grep -q '^Usage: miyu' help.txt
    test -d ${miyu}/lib/miyu/resources
    test -x ${miyu}/lib/miyu/miyu-tui
    mkdir -p "$out"
    cp help.txt "$out/"
  '';
}
