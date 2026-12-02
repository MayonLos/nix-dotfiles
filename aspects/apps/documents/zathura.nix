{ palette }:
{
  pkgs,
  lib,
  config,
  ...
}:

let
  seedFile = import ../../../lib/seed-file.nix { inherit lib pkgs; };
  theme = if palette == null then null else import ./templates.nix { inherit pkgs palette; };
in

{
  programs.zathura = {
    enable = true;
    package = pkgs.zathura;

    extraConfig = ''
      include one-dark
      map <F4> toggle_statusbar
    '';

    options = {
      # Open with the whole page visible. `s` still switches to fit-to-width.
      adjust-open = "best-fit";
      selection-clipboard = "clipboard";

      synctex = true;
      synctex-edit-modifier = "ctrl";

      scroll-page-aware = true;
      database = "sqlite";
      continuous-hist-save = true;

      # Keep PDF recoloring off by default so documents open with their original
      # colors; `^r` can still toggle the dark rendering described by the
      # feature-owned palette file.
      recolor = false;
      recolor-keephue = true;
      recolor-reverse-video = true;

      # Keep the canvas clear; F4 toggles the native statusbar when needed.
      guioptions = "";
      statusbar-page-percent = true;
      statusbar-basename = false;
      window-title-basename = false;
      font = "${if palette == null then "monospace" else palette.fonts.mono} 10";
      page-v-padding = 24;
      page-h-padding = 24;
      statusbar-h-padding = 12;
      statusbar-v-padding = 5;
      statusbar-home-tilde = true;
      incremental-search = true;
      selection-notification = false;
      scroll-step = 30;
      scroll-full-overlap = 0.15;
      zoom-step = 5;
    }
    // lib.optionalAttrs (palette != null) {
      # The palette file owns the main surfaces; these four options cover the
      # loading page and PDF signature badges, which zathura keeps outside its
      # themeable surface set. They stay in the One Dark palette instead of the
      # user's zathurarc so the colors keep one source.
      render-loading-bg = palette.deep;
      render-loading-fg = palette.fg;
      signature-success-color = palette.green;
      signature-error-color = palette.red;
    };
  };

  home.activation.seedZathuraTheme =
    seedFile.mkActivation "${config.xdg.configHome}/zathura/one-dark"
      {
        source = if theme == null then null else theme.zathura;
      };
}
