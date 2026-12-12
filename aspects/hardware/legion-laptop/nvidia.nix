{
  config,
  hostFacts,
  ...
}:
{
  hardware = {
    # Stated here rather than left to Steam: nixpkgs' programs/steam.nix assigns
    # both of these plainly (not mkDefault) whenever Steam is enabled, so the
    # values have to agree with this file or evaluation fails outright.
    graphics = {
      enable = true;
      enable32Bit = true;
    };

    nvidia = {
      modesetting.enable = true;
      powerManagement.enable = true;
      # nixpkgs only emits an explicit NVreg_DynamicPowerManagement=0x02 when
      # this is true. The 620 open modules shipped by 26.11 default the parameter to 3
      # and already runtime-suspend this offload GPU (/proc/driver/nvidia/params
      # and /sys/bus/pci/devices/0000:01:00.0/power/runtime_status); false keeps
      # the driver default instead of overriding it, pending external-monitor,
      # CUDA, gaming and suspend/resume validation on real hardware.
      powerManagement.finegrained = false;
      open = true;
      nvidiaSettings = true;
      package = config.boot.kernelPackages.nvidiaPackages.stable;
      # nvidia-persistenced makes shutdown take the proper driver teardown path,
      # avoiding the nv_drm_master_drop -> ReleaseOwnership NULL deref.
      nvidiaPersistenced = true;
      # The RTX 4060 in this laptop reports NVPCF Dynamic Boost support
      # (/proc/driver/nvidia/gpus/*/power: "Notebook Dynamic Boost: Supported"),
      # so nvidia-powerd may shift package power between CPU and GPU while the
      # GPU is loaded on AC. Upstream enables this by default on supported
      # laptops (Ubuntu 25.04+); it is inert on battery and when the platform
      # lacks NVPCF. Runtime validation still needs real hardware.
      dynamicBoost.enable = true;

      prime = {
        offload = {
          enable = true;
          enableOffloadCmd = true;
        };
        intelBusId = hostFacts.gpu.intelBusId;
        nvidiaBusId = hostFacts.gpu.nvidiaBusId;
      };
    };

    # Generates a CDI specification for the NVIDIA devices at boot. The locked
    # module also wires it into the rootless Docker daemon (CDI feature flag and
    # spec directories), so containers reach the GPU without the legacy runtime.
    nvidia-container-toolkit.enable = true;
  };

  services.xserver.videoDrivers = [
    "nvidia"
  ];
  # PRIME offload already contributes the Intel modesetting device with its
  # BusID; listing modesetting again would duplicate Device/Screen IDs if a
  # real Xorg server were ever enabled.

  environment.etc."nvidia/nvidia-application-profiles-rc.d/50-umbriel-vram-fix.json".text = ''
    {
      "rules": [
        { "pattern": { "feature": "procname", "matches": "umbriel" },
          "profile": "Limit Free Buffer Pool" }
      ],
      "profiles": [
        { "name": "Limit Free Buffer Pool",
          "settings": [ { "key": "GLVidHeapReuseRatio", "value": 0 } ] }
      ]
    }
  '';
}
