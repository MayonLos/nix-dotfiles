{ pkgs, ... }:
{
  # Keep the previous sudo policy: password-authenticated wheel, SETENV,
  # and executable access for all users (authorization still uses sudoers).
  security = {
    sudo.enable = false;
    sudo-rs = {
      enable = true;
      wheelNeedsPassword = true;
      execWheelOnly = false;
      defaultOptions = [ "SETENV" ];
    };
    # GParted's desktop actions and other polkit-aware GUI tools need the
    # setuid pkexec wrapper. programs.gamemode currently mkDefaults this to
    # true, but GParted lives in extra-tools, so keep the dependency explicit.
    polkit.enablePkexecWrapper = true;
  };

  environment.systemPackages = with pkgs; [
    vim
    wget
    lshw
    gnumake
    unzip
    unrar
  ];
}
