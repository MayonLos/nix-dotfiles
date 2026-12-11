{ palette }:
{
  config,
  lib,
  pkgs,
  ...
}:
{
  assertions = [
    {
      assertion = pkgs.stdenv.hostPlatform.system == "x86_64-linux";
      message = "legion-laptop requires the verified x86_64-linux platform";
    }
  ];
  boot = {
    # Keep the LTS kernel and NVIDIA driver on stable's matching package set,
    # without a cross-channel driver recipe. sched_ext is available since 6.12;
    # scx-loader provides the interactive scheduling policy instead of
    # linux-zen.
    kernelPackages = pkgs.linuxPackages;
    kernelModules = [
      "tun"
      "legion_laptop"
    ];
    extraModulePackages = [ pkgs.linuxPackages.lenovo-legion-module ];
    extraModprobeConfig = ''
      options legion_laptop force=1
    '';
    loader = {
      # Boot the default entry immediately; the menu stays reachable by holding
      # Space during boot or with `systemctl reboot --boot-loader-menu=1`.
      # systemd-boot's LoaderTimeMenuUSec put about 1.0 s of the measured
      # 1.55-1.61 s loader phase in the old 1 s menu timeout.
      timeout = 0;
      systemd-boot = {
        enable = true;
        configurationLimit = 30;
        consoleMode = "max";
        editor = false;
        # 26.11 exposes systemd-boot's boot counting. A generation that fails
        # to reach userspace is retried twice and then skipped automatically,
        # which keeps kernel/driver bumps recoverable without the boot menu.
        bootCounting.enable = true;
      };
      efi.canTouchEfiVariables = true;
    };
    supportedFilesystems = [ "ntfs" ];
    initrd = {
      # 26.11 removed scripted stage 1: systemd initrd is the only
      # implementation, so boot.initrd.systemd.enable / verbose are gone.
      # Quietness comes from the kernelParams below (systemd.show_status).
      # Early KMS on the panel's iGPU; keep the offload-only NVIDIA in stage 2.
      kernelModules = [ "i915" ];
    };
    plymouth = {
      enable = true;
      # The custom theme lives in ./plymouth; keep bgrt as the fallback when
      # the host has no appearance palette (no colour source to derive from).
      theme = if palette == null then "bgrt" else "onedark";
      themePackages = lib.optionals (palette != null) [
        (import ./plymouth {
          inherit pkgs palette;
        })
      ];
    };

    tmp.useTmpfs = true;
    kernelParams = [
      "quiet"
      # udev.log_level applies in both stages. PID 1 likewise reads the
      # unprefixed show_status in initrd; rd.systemd.show_status is unsupported.
      "udev.log_level=3"
      "systemd.show_status=auto"
      "split_lock_detect=off"
    ];
    # Firmware and closed-driver messages (ACPI namespace collisions, NVRM
    # SBIOS queries, iTCO watchdog) are not actionable from NixOS and would
    # otherwise fill the boot console. Keep them in the journal at level 0
    # console verbosity; systemd service status still prints.
    consoleLogLevel = 0;
    kernel.sysctl = {
      "vm.max_map_count" = 2147483642;
      "net.core.default_qdisc" = "fq";
      "net.ipv4.tcp_congestion_control" = "bbr";
    };
  };

  console = {
    earlySetup = true;
    # 16x32 cells give a readable 160x50 TTY on the 2560x1600 internal panel.
    font = "ter-v32n";
    packages = [ pkgs.terminus_font ];
  };

  # tmpfs /tmp is too small for large nixpkgs builds, so the daemon builds in /var/tmp
  systemd.services.nix-daemon.environment.TMPDIR = "/var/tmp";

  # Avoid access-time writes for source trees and store reads. Keep filesystem
  # identity in inventory's scan; only this laptop's ext4 policy belongs here.
  fileSystems."/".options = lib.mkIf (config.fileSystems."/".fsType == "ext4") [ "noatime" ];
  powerManagement.enable = true;
}
