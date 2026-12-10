{ pkgs, ... }:
{
  users.groups.legion-conservation = { };
  # sysfs attributes do not inherit udev GROUP/MODE for device nodes.
  # Bind/change also covers a driver rebind; no privileged runtime helper.
  services.udev.extraRules = ''
    ACTION=="add|bind|change", SUBSYSTEM=="platform", DRIVER=="ideapad_acpi", TEST=="conservation_mode", RUN+="${pkgs.coreutils}/bin/chgrp legion-conservation /sys%p/conservation_mode", RUN+="${pkgs.coreutils}/bin/chmod g+w /sys%p/conservation_mode"
  '';
  services = {
    thermald.enable = true;
    power-profiles-daemon.enable = true;
    upower.enable = true;
    # scx-loader supersedes the removed services.scx module in 26.11. Pinning
    # default_sched = scx_lavd starts the load-based autopilot at boot; no
    # extra scheduler arguments, so the power-profile following --autopower
    # mode (which has caused compositor wakeup delays in power-saver) stays off.
    scx-loader = {
      enable = true;
      config.default_sched = "scx_lavd";
    };
  };
}
