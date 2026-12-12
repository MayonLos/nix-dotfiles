{ pkgs, config, ... }:
let
  targets = config.nixDotfiles.graphicalSessionTargets;
  benchmark = import ./package.nix { inherit pkgs; };
in
{
  home.packages = [ benchmark ];

  # One-shot collector: after a login, sample the idle desktop twice (90s and
  # 300s) so the desktop session has a reproducible idle baseline. Type=exec keeps
  # it out of the Home Manager activation path and it exits after the second
  # sample, so it holds no timer between logins.
  systemd.user.services.desktop-benchmark = {
    Unit = {
      Description = "Collect idle desktop session benchmarks";
      PartOf = targets;
      After = targets;
    };
    Service = {
      Type = "exec";
      ExecStart = "${benchmark}/bin/desktop-benchmark";
      TimeoutStartSec = 900;
    };
    Install.WantedBy = targets;
  };
}
