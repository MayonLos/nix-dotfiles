{ palette }:
{
  pkgs,
  lib,
  config,
  ...
}:

let
  hasPalette = palette != null;
  colorMix = import ../../../lib/color-mix.nix { inherit lib; };
  inherit (colorMix) mixHex;
  # Ratio is the weight of the second token; these are One Dark ramp steps,
  # not new source colors.
  mix =
    base: toward: ratio:
    mixHex palette.${base} palette.${toward} ratio;
  ramps = {
    blue = [
      (mix "blue" "brightFg" 0.2)
      palette.blue
      (mix "blue" "bg" 0.25)
      (mix "blue" "bg" 0.45)
      (mix "blue" "bg" 0.62)
      (mix "blue" "bg" 0.76)
    ];
    red = [
      (mix "red" "brightFg" 0.2)
      palette.red
      (mix "red" "bg" 0.25)
      (mix "red" "bg" 0.45)
      (mix "red" "bg" 0.62)
      (mix "red" "bg" 0.76)
    ];
    green = [
      (mix "green" "brightFg" 0.2)
      palette.green
      (mix "green" "bg" 0.25)
      (mix "green" "bg" 0.45)
      (mix "green" "bg" 0.62)
      (mix "green" "bg" 0.76)
    ];
    yellow = [
      (mix "yellow" "brightFg" 0.2)
      palette.yellow
      (mix "yellow" "bg" 0.25)
      (mix "yellow" "bg" 0.45)
      (mix "yellow" "bg" 0.62)
      (mix "yellow" "bg" 0.76)
    ];
    teal = [
      (mix "cyan" "brightFg" 0.2)
      palette.cyan
      (mix "cyan" "bg" 0.25)
      (mix "cyan" "bg" 0.45)
      (mix "cyan" "bg" 0.62)
      (mix "cyan" "bg" 0.76)
    ];
    purple = [
      (mix "purple" "brightFg" 0.2)
      palette.purple
      (mix "purple" "bg" 0.25)
      (mix "purple" "bg" 0.45)
      (mix "purple" "bg" 0.62)
      (mix "purple" "bg" 0.76)
    ];
    # Yami's pink ramp has no One Dark counterpart; it stays in the purple
    # family instead of introducing another source color.
    pink = [
      (mix "purple" "brightFg" 0.2)
      palette.purple
      (mix "purple" "bg" 0.25)
      (mix "purple" "bg" 0.45)
      (mix "purple" "bg" 0.62)
      (mix "purple" "bg" 0.76)
    ];
  };
  greys = [
    palette.border
    (mix "border" "bg" 0.25)
    (mix "border" "bg" 0.45)
    palette.selection
    (mix "selection" "bg" 0.45)
    palette.surface
    palette.bg
    palette.deep
  ];
  whites = [
    palette.brightFg
    palette.brightFg
    (mix "brightFg" "fg" 0.5)
    palette.fg
    (mix "muted" "fg" 0.35)
  ];
  blacks = [
    palette.black
    palette.deep
    palette.bg
    palette.surface
    palette.muted
  ];
  indexed = values: lib.imap1 (index: value: { inherit index value; }) values;
  varsFor =
    prefix: values:
    lib.concatMap (step: [ "--${prefix}${toString step.index}: ${step.value};\n" ]) (indexed values);
  colorVars = lib.concatStrings (
    varsFor "grey" greys
    ++ varsFor "white" whites
    ++ varsFor "black" blacks
    ++ lib.concatLists (lib.mapAttrsToList varsFor ramps)
  );
  theme =
    if hasPalette then
      pkgs.writeText "obs-onedark.ovt" (
        lib.replaceStrings [ "@COLOR_VARS@" "@BRIGHT_FG@" ] [ colorVars palette.brightFg ] (
          builtins.readFile ./resources/obs-onedark.ovt
        )
      )
    else
      null;
  seed = ''
    if ! ${pkgs.python3}/bin/python3 ${./resources/seed-ini-theme.py} --create \
      --section Appearance --key Theme --value com.mayon.OneDark \
      ${lib.escapeShellArg "${config.xdg.configHome}/obs-studio/user.ini"}; then
      echo "warning: could not seed the OBS One Dark theme selection" >&2
    fi
  '';
in
{
  programs.obs-studio = {
    enable = true;
    plugins = with pkgs.obs-studio-plugins; [
      obs-pipewire-audio-capture
      wlrobs
      obs-vkcapture
    ];
  };

  # OBS 32 composes themes from a bundled .obt base (Yami) and variants. The
  # read-only variant lives in the user theme folder OBS discovers, while the
  # activation only fills in a missing [Appearance] Theme selection: an
  # explicit choice made in the GUI is never overwritten.
  xdg.configFile = lib.mkIf hasPalette {
    "obs-studio/themes/onedark.ovt".source = theme;
  };
  home.activation.seedObsTheme = lib.mkIf hasPalette (lib.hm.dag.entryAfter [ "writeBoundary" ] seed);
}
