{
  lib,
  ...
}:
{
  # Bound journal rotation without removing existing logs during configuration work.
  # 26.11 replaced the freeform extraConfig with RFC42-style settings.
  services.journald.settings.Journal.SystemMaxUse = "1G";

  # Chromium/Electron crashes had produced 2.4 GiB of cores by 2026-12-16.
  # Cap the persistent dump store; existing dumps are left for the user.
  systemd.coredump.settings.Coredump.MaxUse = "512M";

  nix = {
    channel.enable = false;
    optimise.automatic = true;
    # /nix/var/log/nix accumulates one directory per failed or kept build and
    # nothing prunes it; nh only removes generations. 26.11 added retention.
    buildLogRetention = "30d";
    settings = {
      # NixOS supplies root trust and the official cache signing key. Keep
      # only additional keys here, avoiding duplicate generated declarations.
      keep-outputs = false;
      # The first three mirrors serve cache.nixos.org content and are signed
      # with the same key, so they need no extra trusted-public-keys entry.
      # Probed on 2026-11-23: narinfo fetches took 0.04-0.07 s (USTC), 0.16 s
      # (NJU) and 0.23-0.26 s (CERNET); Tsinghua returned 404 for every store
      # path and was left out. A path missing from one cache falls through to
      # the next substituter, ending at the official cache. Priorities are
      # ascending because a lower value is queried first.
      # NixOS appends cache.nixos.org with mkAfter; its nix-cache-info
      # advertises Priority 40, which would tie nix-community and outrank
      # Numtide (45) and this explicit official entry (50).
      # force: the appended official entry would join at Priority 40 and duplicate the explicit cache; replace the list instead.
      substituters = lib.mkForce [
        "https://mirrors.ustc.edu.cn/nix-channels/store?priority=10"
        "https://mirrors.nju.edu.cn/nix-channels/store?priority=20"
        "https://mirrors.cernet.edu.cn/nix-channels/store?priority=30"
        "https://nix-community.cachix.org?priority=40"
        # Prebuilt AI coding agents from the llm-agents.nix flake input.
        "https://cache.numtide.com?priority=45"
        "https://cache.nixos.org?priority=50"
      ];
      trusted-public-keys = [
        "nix-community.cachix.org-1:mB9FSh9qf2dCimDSUo8Zy7bkq5CX+/rkCWyvRCYg3Fs="
        "niks3.numtide.com-1:DTx8wZduET09hRmMtKdQDxNNthLQETkc/yaX7M4qK0g="
      ];
      experimental-features = [
        "nix-command"
        "flakes"
      ];
    };
  };
}
