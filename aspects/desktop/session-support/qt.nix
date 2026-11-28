{ palette }:
{
  pkgs,
  config,
  lib,
  ...
}:
{
  imports = [ (import ./kde.nix { inherit palette; }) ];
  xdg.configFile."qt6ct/qss/one-dark.qss".source =
    (import ./qt-style.nix { inherit pkgs palette; }).stylesheet;
  # qt6ct owns the mutable GUI configuration. HM provides a read-only
  # stylesheet and seeds the missing palette/default files once.
  home.activation =
    let
      seedFile = import ../../../lib/seed-file.nix { inherit lib pkgs; };
      desktop = palette;
      configHome = config.xdg.configHome;
      qt6ctDir = "${configHome}/qt6ct";
      qt6ctConfig = "${qt6ctDir}/qt6ct.conf";
      colorScheme = "${qt6ctDir}/colors/one-dark.conf";
      # qt5ct reads the same palette file: the QSettings colour roles did not
      # change between Qt 5 and Qt 6. Octave is the only Qt 5 application and
      # pins QT_QPA_PLATFORMTHEME to qt5ct in its own wrapper.
      qt5ctDir = "${configHome}/qt5ct";
      qt5ctConfig = "${qt5ctDir}/qt5ct.conf";
      # qt6ct 0.11's stylesheet picker scans userStyleSheetPath(), which is
      # <config>/qt6ct/qss; keep the HM resource discoverable there.
      stylesheet = "${qt6ctDir}/qss/one-dark.qss";
      # qt6ct 0.11 reads Interface/stylesheets via QSettings as a QStringList.
      # Its INI form is a comma-separated QStringList with QSettings quoting.
      mkConf = pkgs.writeText "qt6ct.conf" ''
        [Appearance]
        color_scheme_path=${colorScheme}
        custom_palette=true
        icon_theme=${desktop.iconTheme}
        standard_dialogs=xdgdesktopportal
        style=Fusion

        # Ten-field QFont serialization uses the legacy normal weight 50.
        [Fonts]
        general="${palette.fonts.sans},10.5,-1,5,50,0,0,0,0,0"
        fixed="${palette.fonts.mono},11,-1,5,50,0,0,0,0,0"

        [Interface]
        stylesheets=${stylesheet}
      '';
      # qt5ct 1.9 has no stylesheet field; palette, icons and Fusion are what
      # it reads. Fonts mirror qt6ct so the one Qt 5 application uses the same
      # faces as the rest of the session.
      mkQt5ctConf = pkgs.writeText "qt5ct.conf" ''
        [Appearance]
        color_scheme_path=${colorScheme}
        custom_palette=true
        icon_theme=${desktop.iconTheme}
        standard_dialogs=default
        style=Fusion

        [Fonts]
        general="${palette.fonts.sans},10.5,-1,5,50,0,0,0,0,0"
        fixed="${palette.fonts.mono},11,-1,5,50,0,0,0,0,0"
      '';
      initialPalette =
        let
          roles = [
            "WindowText"
            "Button"
            "Light"
            "Midlight"
            "Dark"
            "Mid"
            "Text"
            "BrightText"
            "ButtonText"
            "Base"
            "Window"
            "Shadow"
            "Highlight"
            "HighlightedText"
            "Link"
            "LinkVisited"
            "AlternateBase"
            "NoRole"
            "ToolTipBase"
            "ToolTipText"
            "PlaceholderText"
            "Accent"
          ];
          activeColors = {
            WindowText = palette.brightFg;
            Button = palette.surface;
            Light = palette.border;
            Midlight = palette.selection;
            Dark = palette.deep;
            Mid = palette.surface;
            Text = palette.brightFg;
            BrightText = palette.brightFg;
            ButtonText = palette.brightFg;
            Base = palette.deep;
            Window = palette.bg;
            Shadow = palette.black;
            Highlight = palette.selection;
            HighlightedText = palette.brightFg;
            Link = palette.blue;
            LinkVisited = palette.purple;
            AlternateBase = palette.surface;
            NoRole = palette.bg;
            ToolTipBase = palette.surface;
            ToolTipText = palette.brightFg;
            PlaceholderText = palette.fg;
            Accent = palette.blue;
          };
          disabledColors = activeColors // {
            WindowText = palette.fg;
            Text = palette.fg;
            ButtonText = palette.fg;
            HighlightedText = palette.fg;
            Link = palette.fg;
            LinkVisited = palette.fg;
            Accent = palette.fg;
          };
          serialize = colors: lib.concatMapStringsSep ", " (role: colors.${role}) roles;
        in
        pkgs.writeText "qt6ct-initial-palette.conf" ''
          [ColorScheme]
          active_colors=${serialize activeColors}
          disabled_colors=${serialize disabledColors}
          inactive_colors=${serialize activeColors}
        '';
      migrate = pkgs.writeText "qt6ct-migrate.py" (builtins.readFile ./resources/qt/migrate-qt6ct.py);
      safeSeed =
        target: source:
        lib.hm.dag.entryAfter [ "writeBoundary" ] ''
          if run ${pkgs.python3}/bin/python3 ${migrate} --safe-destination ${lib.escapeShellArg target}; then
            ${seedFile.mkScript target { inherit source; }}
          fi
        '';
    in
    {
      seedQt6ctConfig = safeSeed qt6ctConfig mkConf;
      seedQt5ctConfig = safeSeed qt5ctConfig mkQt5ctConf;
      # The palette argument repairs a dangling colors/noctalia.conf left by
      # Noctalia's reversible Qt template; other paths stay a user choice.
      migrateQt6ctFonts = lib.hm.dag.entryAfter [ "seedQt6ctConfig" ] ''
        run ${pkgs.python3}/bin/python3 ${migrate} ${lib.escapeShellArg qt6ctConfig} ${lib.escapeShellArg stylesheet} ${lib.escapeShellArg desktop.iconTheme} ${lib.escapeShellArg palette.fonts.sans} ${lib.escapeShellArg palette.fonts.mono} ${lib.escapeShellArg colorScheme}
      '';
      migrateQt5ct = lib.hm.dag.entryAfter [ "seedQt5ctConfig" ] ''
        run ${pkgs.python3}/bin/python3 ${migrate} --qt5ct ${lib.escapeShellArg qt5ctConfig} ${lib.escapeShellArg stylesheet} ${lib.escapeShellArg desktop.iconTheme} ${lib.escapeShellArg palette.fonts.sans} ${lib.escapeShellArg palette.fonts.mono} ${lib.escapeShellArg colorScheme}
      '';
      seedQt6ctPalette = safeSeed colorScheme initialPalette;
    };
}
