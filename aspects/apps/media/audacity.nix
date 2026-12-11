{ pkgs, ... }:
{
  # Audacity 4.0 is a Qt/MuseScore-framework rewrite: the old wxWidgets
  # `[GUI] Theme` key in ~/.config/audacity/audacity.cfg no longer exists and
  # the application owns its new settings store. Upstream's Linux main()
  # forces QT_QPA_PLATFORM=xcb plus a GTK3 platform theme unless
  # AU_QT_QPA_PLATFORM is set, so the session renders it through Xwayland; the
  # qt6ct palette does not apply. Setting AU_QT_QPA_PLATFORM=wayland is an
  # upstream availability switch, not a supported Wayland path (upstream
  # notes remaining Wayland problems), so this feature only installs the
  # package and leaves the platform choice to the application.
  home.packages = [ pkgs.audacity ];
}
