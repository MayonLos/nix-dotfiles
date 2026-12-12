{ lib, ... }:
{
  # Noctalia-family compositor. It is registered as an additional display
  # manager session; Mango remains the default session in Noctalia Greeter.
  programs.umbriel.enable = true;

  # Umbriel starts Xwayland lazily; the executable must be on the session PATH.
  programs.xwayland.enable = lib.mkDefault true;
}
