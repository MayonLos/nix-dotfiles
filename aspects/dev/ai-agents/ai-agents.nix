{
  pkgs,
  ...
}:

# AI coding agents. DSH and Antigravity come from the llm-agents.nix flake
# input rather than nixpkgs; those packages are prebuilt on cache.numtide.com
# (configured in aspects/system/maintenance/nix.nix), and the command wrapper
# below reuses them. Miyu ships only as a prebuilt release, pinned in miyu.nix.
# `dsh web` already serves the official UI and opens the default browser, so the
# removed Web-app launcher and Chromium profile were redundant.
let
  agents = pkgs.local;
  miyu = import ./miyu.nix { inherit pkgs; };

  # The pinned llm-agents recipe now applies the Node frame-pointer workaround
  # from NixOS/nixpkgs#565667 and llm-agents.nix#9994 to both app-boot entry
  # points (index.js and worker/profile-resolution-bootstrap.js), using plain
  # require() with --expose-internals. Reapplying our old replacement fails
  # because upstream has already removed the native-addon expression.
  dshCli = agents.dsh;

  # Keep the Harness home the removed launcher created: it owns the profiles,
  # plugin installs and session history this machine already uses. Explicit
  # DSH_HOME still supports isolated scripts and CI.
  dshCommand = pkgs.writeShellScriptBin "dsh" ''
    dsh_home="''${DSH_HOME:-}"
    if [[ "$dsh_home" =~ ^[[:space:]]*$ ]]; then
      dsh_home="''${XDG_DATA_HOME:-$HOME/.local/share}/dsh-desktop/harness"
    fi
    export DSH_HOME="$dsh_home"
    exec ${pkgs.lib.getExe dshCli} "$@"
  '';

in
{
  home.packages = [
    # CLI plus the `dsh web` server (opens the default browser). Runtime state
    # stays in $XDG_DATA_HOME/dsh-desktop/harness (defaulting to
    # ~/.local/share) so removing the launcher did not move the sessions.
    dshCommand

    # Miyu terminal edition. The bundle includes the TUI; its optional web UI
    # is installed on demand into user data with `miyu pkg install webui`.
    miyu

    # Google Antigravity desktop (command `antigravity`) and CLI (`agy`).
    # Both are the llm-agents binaries; login stays outside Nix.
    agents.antigravity-hub
    agents.antigravity-cli
  ];
}
