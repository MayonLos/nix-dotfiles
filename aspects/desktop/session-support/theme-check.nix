{
  pkgs,
  home,
  palette,
}:
let
  python = pkgs.python3.withPackages (p: [
    p.pygobject3
    p.tinycss2
  ]);
  paletteJson = pkgs.writeText "gtk-qt-palette.json" (builtins.toJSON palette);
  replaceConfig =
    strings: builtins.replaceStrings [ home.xdg.configHome ] [ "$XDG_CONFIG_HOME" ] strings;
  qtSeed = pkgs.writeText "qt-theme-seed.sh" (
    replaceConfig home.home.activation.seedQt6ctConfig.data
  );
  qtPaletteSeed = pkgs.writeText "qt-palette-seed.sh" (
    replaceConfig home.home.activation.seedQt6ctPalette.data
  );
  qtMigration = pkgs.writeText "qt-theme-migrate.sh" (
    replaceConfig home.home.activation.migrateQt6ctFonts.data
  );
  qss = home.xdg.configFile."qt6ct/qss/one-dark.qss".source;
in
assert home.gtk.theme.name == "adw-gtk3-dark";
assert home.gtk.font.name == palette.fonts.sans;
assert home.gtk.font.size == 10.5;
assert home.gtk.iconTheme.name == palette.iconTheme;
assert palette.iconTheme == "WhiteSur-dark";
assert home.gtk.iconTheme.package == pkgs.whitesur-icon-theme;
assert home.home.pointerCursor.name == "Bibata-Modern-Ice";
assert home.home.pointerCursor.size == 24;
assert home.home.pointerCursor.package == pkgs.bibata-cursors;
assert home.dconf.settings."org/gnome/desktop/interface".icon-theme == palette.iconTheme;
# Qt 5 theme tooling was removed when its last consumer (Octave) moved to Qt 6;
# keep the dead package and activation entries from returning unnoticed.
assert !(builtins.any (p: (p.pname or "") == "qt5ct") home.home.packages);
assert !(home.home.activation ? seedQt5ctConfig);
assert !(home.home.activation ? migrateQt5ct);
assert home.xdg.configFile ? "gtk-3.0/gtk.css";
assert home.xdg.configFile ? "gtk-4.0/gtk.css";
pkgs.runCommand "gtk-qt-theme-check" {
  PALETTE_JSON = paletteJson;
  CHECK_CSS = ./resources/gtk/check-css.py;
  GTK3_CSS = home.xdg.configFile."gtk-3.0/gtk.css".source;
  GTK4_CSS = home.xdg.configFile."gtk-4.0/gtk.css".source;
  QSS_SOURCE = qss;
  QT_RENDER_SOURCE = ./resources/qt/check-render.cpp;
  QT_SVG_PLUGIN_PATH = "${pkgs.qt6Packages.qtsvg}/${pkgs.qt6Packages.qtbase.qtPluginPrefix}";
  QT_SEED = qtSeed;
  QT_PALETTE_SEED = qtPaletteSeed;
  QT_MIGRATION = qtMigration;
  GTK_THEME_PACKAGE = home.gtk.theme.package;
  GTK_THEME_NAME = home.gtk.theme.name;
  ICON_PACKAGE = home.gtk.iconTheme.package;
  ICON_NAME = home.gtk.iconTheme.name;
  PRODUCTION_CONFIG_HOME = home.xdg.configHome;
  EXPECTED_SANS = "${palette.fonts.sans},10.5,-1,5,50,0,0,0,0,0";
  EXPECTED_MONO = "${palette.fonts.mono},11,-1,5,50,0,0,0,0,0";
  FONTCONFIG_FILE = pkgs.makeFontsConf {
    fontDirectories = [
      pkgs.inter
      pkgs.maple-mono.NF-CN
    ];
  };
  nativeBuildInputs = [
    python
    pkgs.gobject-introspection
    pkgs.pkg-config
    pkgs.stdenv.cc
  ];
  buildInputs = [
    pkgs.gtk3
    pkgs.gtk4
    pkgs.qt6Packages.qtbase
    pkgs.qt6Packages.qtsvg
  ];
} "bash ${./resources/gtk/check-theme.sh}"
