{ host }: {
  programs.nh = {
    enable = true;
    flake = host.flakePath;
    clean = {
      enable = true;
      extraArgs = "--keep 5 --keep-since 14d --keep-one";
    };
  };

  # A missed weekly run is caught up as soon as the timer starts during boot.
  # Without a delay that runs nix-collect-garbage underneath boot and login: on
  # 2026-11-30 the catch-up GC started 9 s into boot and kept the boot
  # transaction open until 42 s. RandomizedDelaySec also applies to the
  # Persistent catch-up (systemd.timer(5)), so the cleanup is spread over the
  # first hour after boot instead of overlapping it.
  systemd.timers.nh-clean.timerConfig.RandomizedDelaySec = "1h";
}
