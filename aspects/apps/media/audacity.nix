{ pkgs, ... }:
{
  # Audacity 4.0 is a Qt/MuseScore-framework rewrite: the old wxWidgets
  # `[GUI] Theme` key in ~/.config/audacity/audacity.cfg no longer exists and
  # the application owns its new settings store. Theme selection follows the
  # system Qt style, which the session already forces dark through qt6ct, so
  # this feature only installs the package.
  home.packages = [ pkgs.audacity ];
}
