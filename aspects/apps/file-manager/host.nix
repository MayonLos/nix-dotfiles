{
  pkgs,
  ...
}:

let
  fileManager = import ./packages.nix { inherit pkgs; };
in
{
  # The locked programs.thunar module has no package option. Reproduce its
  # four registrations for the same tailored package used by HM and D-Bus.
  environment.systemPackages = [
    fileManager.thunarWithPlugins
    pkgs.luciole
  ];
  services.dbus.packages = [ fileManager.thunarWithPlugins ];
  systemd.packages = [ fileManager.thunarWithPlugins ];
  programs.xfconf.enable = true;
  programs.dconf.enable = true;

  # Luciole provides the FileChooser portal backend. The Mango session's
  # preference is declared in the Mango portal module; keep GTK as fallback
  # and prepare the same preference for the Umbriel session.
  xdg.portal = {
    extraPortals = [ pkgs.luciole ];
    config.umbriel."org.freedesktop.impl.portal.FileChooser" = [
      "luciole"
      "gtk"
    ];
  };

  services = {
    # GVfs pulls in udisks2 itself; Tumbler is the thumbnailer.
    gvfs.enable = true;
    tumbler.enable = true;
  };

  # gvfsd-metadata handles one journaled Remove per deleted file. Emptying a
  # modpack-sized trash kept it at 100% CPU for minutes, and Thunar's D-Bus calls
  # hit the 25 s timeout. Nothing here relies on metadata writes; D-Bus activation
  # then fails immediately and existing metadata files are left in place.
  systemd.user.units."gvfs-metadata.service".enable = false;
}
