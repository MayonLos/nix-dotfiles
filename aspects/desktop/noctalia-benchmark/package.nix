{ pkgs }:
pkgs.writeShellApplication {
  name = "desktop-benchmark";
  runtimeInputs = [
    pkgs.coreutils
    pkgs.gawk
    pkgs.procps
    pkgs.systemd
  ];
  text = builtins.readFile ./benchmark.sh;
}
