{
  pkgs,
  home,
  ...
}:
let
  frpc = import ./package.nix { inherit pkgs; };
  launcher = builtins.head (builtins.filter (p: (p.name or "") == "sakura-frpc") home.home.packages);
in
assert
  builtins.length (builtins.filter (p: (p.name or "") == "sakura-frpc") home.home.packages) == 1;
assert builtins.any (
  p: (p.pname or "") == "sakura-frpc" && (p.version or "") == frpc.version
) home.home.packages;
{
  sakura-frpc = pkgs.runCommand "sakura-frpc-check" { } ''
    HOME="$TMPDIR" ${frpc}/bin/frpc -V | tee version.txt
    grep -F '${frpc.version}' version.txt
    set +e
    usage="$(${launcher}/bin/sakura-frpc 2>&1)"
    rc=$?
    set -e
    test "$rc" -eq 2
    printf '%s\n' "$usage" | grep -F 'sakura-frpc <隧道 ID>'
    mkdir -p "$out"
    cp version.txt "$out/"
  '';
}
