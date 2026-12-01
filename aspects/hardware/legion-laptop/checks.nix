{
  pkgs,
  nixos,
  home,
  ...
}:
let
  tool = import ./conservation.nix { inherit pkgs; };
in
{
  legion-conservation =
    assert nixos.services.power-profiles-daemon.enable;
    assert !nixos.services.tlp.enable;
    assert nixos.services.scx.scheduler == "scx_lavd";
    assert nixos.services.scx.extraArgs == [ ];
    assert nixos.nix.daemonCPUSchedPolicy == "idle";
    assert nixos.nix.daemonIOSchedClass == "idle";
    assert nixos.users.groups ? legion-conservation;
    assert builtins.elem "legion-conservation" nixos.users.users.mayon.extraGroups;
    assert pkgs.lib.hasInfix "DRIVER==\"ideapad_acpi\"" nixos.services.udev.extraRules;
    assert pkgs.lib.hasInfix "chmod g+w /sys%p/conservation_mode" nixos.services.udev.extraRules;
    # NVIDIA power/PRIME policy. The runtime D3 behaviour comes from the locked
    # 595 open modules, not from this option; keep the declaration and the
    # module parameters the driver actually receives under test.
    assert nixos.hardware.nvidia.open;
    assert nixos.hardware.nvidia.modesetting.enable;
    assert nixos.hardware.nvidia.powerManagement.enable;
    assert !nixos.hardware.nvidia.powerManagement.finegrained;
    assert nixos.hardware.nvidia.powerManagement.kernelSuspendNotifier;
    assert pkgs.lib.versionAtLeast nixos.hardware.nvidia.package.version "595";
    assert nixos.hardware.nvidia.dynamicBoost.enable;
    assert nixos.systemd.services ? nvidia-powerd;
    assert nixos.hardware.nvidia.nvidiaPersistenced;
    assert nixos.hardware.nvidia.prime.offload.enable;
    assert nixos.hardware.nvidia.prime.offload.enableOffloadCmd;
    assert nixos.hardware.nvidia.prime.intelBusId != "";
    assert nixos.hardware.nvidia.prime.nvidiaBusId != "";
    assert nixos.hardware.nvidia.prime.intelBusId != nixos.hardware.nvidia.prime.nvidiaBusId;
    assert nixos.hardware.nvidia-container-toolkit.enable;
    assert pkgs.lib.hasInfix "NVreg_PreserveVideoMemoryAllocations=1" nixos.boot.extraModprobeConfig;
    assert pkgs.lib.hasInfix "NVreg_UseKernelSuspendNotifiers=1" nixos.boot.extraModprobeConfig;
    assert pkgs.lib.hasInfix "nvidia-drm fbdev=1 modeset=1" nixos.boot.extraModprobeConfig;
    # Intel media stack must stay available for VA-API on the iGPU.
    assert pkgs.lib.any (
      p: (p.pname or "") == "intel-media-driver"
    ) nixos.hardware.graphics.extraPackages;
    assert pkgs.lib.any (p: (p.pname or "") == "vpl-gpu-rt") nixos.hardware.graphics.extraPackages;
    # Narrow power/thermal policy: thermald, PPD, upower and one OOM policy.
    assert nixos.services.thermald.enable;
    assert nixos.services.upower.enable;
    assert nixos.powerManagement.enable;
    assert nixos.services.earlyoom.enable;
    assert nixos.services.earlyoom.freeMemThreshold == 5;
    assert nixos.services.earlyoom.freeSwapThreshold == 10;
    assert !nixos.systemd.oomd.enable;
    assert nixos.zramSwap.enable;
    assert nixos.boot.kernel.sysctl."vm.swappiness" == 100;
    assert nixos.boot.kernel.sysctl."vm.page-cluster" == 0;
    assert nixos.nix.settings.max-jobs == 2;
    assert nixos.nix.settings.cores == 8;
    assert builtins.elem "legion_laptop" nixos.boot.kernelModules;
    # No menu wait: systemd-boot boots the default entry immediately and the
    # menu is reachable by holding Space. ~1 s of the measured loader phase was
    # this timeout.
    assert nixos.boot.loader.timeout == 0;
    pkgs.runCommand "legion-conservation-check" { } ''
      mkdir -p "$TMPDIR/sys/device"
      substitute ${tool}/bin/legion-conservation "$TMPDIR/tool" \
        --replace-fail '/sys/bus/platform/drivers/ideapad_acpi/*/conservation_mode' "$TMPDIR/sys/*/conservation_mode"
      chmod +x "$TMPDIR/tool"
      test -z "$("$TMPDIR/tool" status)"
      if "$TMPDIR/tool" toggle; then exit 1; fi
      printf '0\n' > "$TMPDIR/sys/device/conservation_mode"
      test -z "$("$TMPDIR/tool" status)"
      "$TMPDIR/tool" toggle
      test "$(cat "$TMPDIR/sys/device/conservation_mode")" = 1
      test "$("$TMPDIR/tool" status)" = 养护
      "$TMPDIR/tool" toggle
      test "$(cat "$TMPDIR/sys/device/conservation_mode")" = 0
      printf '2\n' > "$TMPDIR/sys/device/conservation_mode"
      if "$TMPDIR/tool" toggle; then exit 1; fi
      test "$(cat "$TMPDIR/sys/device/conservation_mode")" = 2
      printf '0\n' > "$TMPDIR/sys/device/conservation_mode"
      mkdir "$TMPDIR/sys/second"
      printf '0\n' > "$TMPDIR/sys/second/conservation_mode"
      if "$TMPDIR/tool" toggle; then exit 1; fi
      test "$(cat "$TMPDIR/sys/device/conservation_mode")" = 0
      test "$(cat "$TMPDIR/sys/second/conservation_mode")" = 0
      rm "$TMPDIR/sys/second/conservation_mode"
      "$TMPDIR/tool" on
      test "$(cat "$TMPDIR/sys/device/conservation_mode")" = 1
      "$TMPDIR/tool" on
      test "$(cat "$TMPDIR/sys/device/conservation_mode")" = 1
      "$TMPDIR/tool" off
      "$TMPDIR/tool" off
      test "$(cat "$TMPDIR/sys/device/conservation_mode")" = 0
      touch "$out"
    '';
}
