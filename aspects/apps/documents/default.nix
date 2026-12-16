{
  den.aspects.documents = { user, ... }: {
    homeManager =
      {
        pkgs,
        lib,
        ...
      }:
      let
        hasPalette = user.appearance != null;
        # OCRmyPDF defaults to Tesseract with all language data (~1 GiB).
        # Reuse the shared English + Simplified Chinese + OSD build from nix/pkgs.nix.
        ocrmypdf = pkgs.python3Packages.toPythonApplication (
          pkgs.python3Packages.ocrmypdf.override { tesseract = pkgs.tesseractOcr; }
        );
        templates =
          if hasPalette then
            import ./templates.nix {
              # The palette is consumed directly by zathura/obsidian; a missing
              # appearance leaves the stock application theme in place.
              inherit pkgs;
              palette = user.appearance;
            }
          else
            { };
      in
      {
        imports = [
          (import ./zathura.nix { palette = user.appearance; })
          (import ./zotero.nix { palette = user.appearance; })
          (import ./gimp.nix { palette = user.appearance; })
          (import ./libreoffice.nix { palette = user.appearance; })
        ];
        # Both document themes are plain files rendered by Nix. Zathura reads a
        # seeded include file; Obsidian gets a managed snippet written into each
        # registered vault and enabled in its appearance.json.
        home.activation.seedObsidianTheme = lib.mkIf hasPalette (
          lib.hm.dag.entryAfter [ "writeBoundary" ] ''
            # Home Manager activation does not export XDG_CONFIG_HOME; the
            # seed must fall back to the default path itself.
            export XDG_CONFIG_HOME="''${XDG_CONFIG_HOME:-$HOME/.config}"
            if [ -d "$XDG_CONFIG_HOME" ]; then
              run ${pkgs.python3}/bin/python ${./resources/obsidian_theme.py} install \
                ${lib.escapeShellArg "${templates.obsidian}"} \
                || echo "warning: could not write the Obsidian theme snippet" >&2
            fi
          ''
        );
        xdg.mimeApps = {
          enable = true;
          associations.added = {
            "application/epub+zip" = [ "com.github.johnfactotum.Foliate.desktop" ];
            "application/msword" = [
              "writer.desktop"
            ];
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document" = [
              "writer.desktop"
            ];
            "application/vnd.ms-excel" = [
              "calc.desktop"
            ];
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" = [
              "calc.desktop"
            ];
            "application/vnd.ms-powerpoint" = [
              "impress.desktop"
            ];
            "application/vnd.openxmlformats-officedocument.presentationml.presentation" = [
              "impress.desktop"
            ];
            "application/vnd.oasis.opendocument.text" = [
              "writer.desktop"
            ];
            "application/vnd.oasis.opendocument.spreadsheet" = [
              "calc.desktop"
            ];
            "application/vnd.oasis.opendocument.presentation" = [
              "impress.desktop"
            ];
          };
          defaultApplications = {
            "application/pdf" = [ "org.pwmt.zathura-pdf-mupdf.desktop" ];
            "application/epub+zip" = [ "com.github.johnfactotum.Foliate.desktop" ];
            "application/msword" = [ "writer.desktop" ];
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document" = [
              "writer.desktop"
            ];
            "application/vnd.ms-excel" = [ "calc.desktop" ];
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" = [
              "calc.desktop"
            ];
            "application/vnd.ms-powerpoint" = [ "impress.desktop" ];
            "application/vnd.openxmlformats-officedocument.presentationml.presentation" = [
              "impress.desktop"
            ];
            "application/vnd.oasis.opendocument.text" = [ "writer.desktop" ];
            "application/vnd.oasis.opendocument.spreadsheet" = [ "calc.desktop" ];
            "application/vnd.oasis.opendocument.presentation" = [ "impress.desktop" ];
          };
        };
        home.packages = with pkgs; [
          ocrmypdf
          qpdf
          foliate
          pandoc
          typst
          obsidian
          zotero
          # The Qt-enabled package can still auto-select GTK in the session.
          # Prefer its native Qt6 UI and recolor the application icons for the
          # dark chrome without changing any personal LO settings: the icon
          # style and Application Colors live in registrymodifications.xcu,
          # which LibreOffice rewrites on exit and this feature must not own.
          # VCL_ICONS_FOR_DARK_THEME is LibreOffice's documented dark-icon
          # switch; explicit environment values still win over --set-default.
          (libreoffice-qt.override {
            extraMakeWrapperArgs = [
              "--set-default"
              "SAL_USE_VCLPLUGIN"
              "qt6"
              "--set-default"
              "VCL_ICONS_FOR_DARK_THEME"
              "1"
            ];
          })
          hunspell
          hunspellDicts.en_US
          hyphenDicts.en_US
        ];
      };
  };
}
