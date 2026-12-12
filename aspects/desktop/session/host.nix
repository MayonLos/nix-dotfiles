_: {
  # Every nixpkgs Wayland session module (including `programs.umbriel`)
  # enables services.graphical-desktop, and graphical-desktop.nix turns
  # speechd on with `lib.mkDefault`. That drags in speech-dispatcher and,
  # behind it, mbrola-voices -- 630 MB of text-to-speech voice data for a
  # screen reader nothing here uses. A plain assignment outranks that default.
  # The only thing that stops working is "read aloud" in browsers; flip this
  # back if that is ever wanted.
  services.speechd.enable = false;
}
