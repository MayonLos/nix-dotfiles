{ lib, ... }:
{
  # Noctalia-family compositor. It is the host's only registered display
  # manager session and the Noctalia Greeter default selection.
  programs.umbriel.enable = true;

  # Umbriel starts Xwayland lazily; the executable must be on the session PATH.
  programs.xwayland.enable = lib.mkDefault true;
}
