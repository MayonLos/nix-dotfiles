{ palette }:
{
  pkgs,
  lib,
  config,
  ...
}:
let
  # In nixpkgs' JetBrains 2026.2 packages, autoPatchelf leaves the RPATH of
  # lib/skiko-awt-runtime-all/libskiko-linux-x64.so pointing at the build
  # directory (/build/...), so libGL/libX11/libfontconfig/libstdc++ cannot be
  # resolved at runtime. The Compose renderer then fails to load and the welcome
  # screen spins forever with clicks doing nothing. Upstream's extraLdPath
  # argument goes through extendMkDerivation and cannot be reached via
  # overrideAttrs, hence this outer wrapper adding those libs to
  # LD_LIBRARY_PATH.
  skikoLibs = with pkgs; [
    libGL
    libx11
    fontconfig
    stdenv.cc.cc.lib
  ];
  desktopSchemas = "${pkgs.gsettings-desktop-schemas}/share/gsettings-schemas/${pkgs.gsettings-desktop-schemas.name}";

  fixSkiko =
    ide:
    pkgs.symlinkJoin {
      name = "${ide.pname}-${ide.version}-skiko-fix";
      paths = [ ide ];
      nativeBuildInputs = [ pkgs.makeWrapper ];
      postBuild = ''
        # With a single input buildEnv symlinks $out/bin straight at the original
        # package; expand it into a real directory first.
        if [ -L "$out/bin" ]; then
          target=$(readlink -f "$out/bin")
          rm "$out/bin"
          mkdir "$out/bin"
          ln -s "$target"/* "$out/bin/"
        fi
        wrapProgram "$out/bin/${ide.meta.mainProgram}" \
          --prefix LD_LIBRARY_PATH : "${lib.makeLibraryPath skikoLibs}" \
          --prefix PATH : "${lib.makeBinPath [ pkgs.glib ]}" \
          --prefix XDG_DATA_DIRS : "${desktopSchemas}" \
          --add-flags '-Dide.expansion.hints.enabled=false'
      '';
      inherit (ide) meta;
    };

  hasPalette = palette != null;
  # Missing ~/.config/JetBrains product directories are never created: the
  # activation only adds colors/OneDarkMayon.icls and seeds a missing global
  # scheme selection on products that already exist. An explicit scheme choice
  # in options/colors.scheme.xml is preserved.
  scheme =
    if hasPalette then
      import ./scheme.nix {
        inherit pkgs lib palette;
      }
    else
      null;
  seed = ''
    if ! ${pkgs.python3}/bin/python3 ${./resources/seed-colors.py} \
      ${lib.escapeShellArg "${scheme.file}"} \
      ${lib.escapeShellArg config.xdg.configHome}; then
      echo "warning: could not install the JetBrains One Dark colour scheme" >&2
    fi
  '';
in
{
  assertions = [
    {
      assertion = hasPalette;
      message = "Select an appearance palette for the JetBrains One Dark colour scheme";
    }
  ];

  # On this Wayland session + JBR 25's WLToolkit, AbstractExpandableItemsHandler's tiny
  # MovablePopup (the clipped end of a tree/list row) takes focus away from its
  # owner despite being non-focusable, then immediately disposes itself. Live
  # window tracing on 2026-10-17 confirmed the repeating JWindow/focus cycle.
  # Disable only these overflow hints across the shared IntelliJ platform;
  # completion, documentation and ordinary tooltips keep their normal behavior.
  # 26.11 renamed jetbrains.idea to intellij-idea; the old attribute emits a
  # warning on instantiation.
  home.packages = map fixSkiko [
    pkgs."intellij-idea"
    pkgs.pycharm
  ];

  home.activation.seedJetbrainsColors = lib.mkIf hasPalette (
    lib.hm.dag.entryAfter [ "writeBoundary" ] seed
  );
}
