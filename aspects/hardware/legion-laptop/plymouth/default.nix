# One Dark Plymouth theme for the systemd-boot + systemd-initrd boot path.
#
# The theme uses plymouth's stock `two-step` plugin: its password dialog is
# built in, so a future initrd password prompt keeps working without a custom
# script. Only generated assets (ImageMagick at build time) are used; the
# background is a two-colour gradient, so no external image is needed.
#
# Keep the colour roles in sync with aspects/appearance/appearance/onedark.nix;
# boot.nix passes the host-selected palette in, this file never owns literals.
{ pkgs, palette }:
let
  inherit (pkgs) lib;

  # plymouth's key files want 0xRRGGBB.
  hex = color: "0x" + lib.removePrefix "#" color;

  font = "${pkgs.dejavu_fonts.minimal}/share/fonts/truetype/DejaVuSans.ttf";

  # throbber-*.png is loaded by scandir order; two-step's default throbber
  # duration is 2 s, so 30 frames is a smooth-ish 15 fps.
  frameCount = 30;
  frameStep = 360 / frameCount;

  assets =
    pkgs.runCommand "onedark-plymouth-assets"
      {
        nativeBuildInputs = [ pkgs.imagemagick ];
        inherit font frameCount frameStep;
      }
      ''
        mkdir -p "$out"
        cd "$out"

        # Password/entry field drawn by the stock two-step dialog.
        magick -size 360x44 xc:none \
          -fill '${palette.deep}' -stroke '${palette.border}' -strokewidth 1 \
          -draw 'roundrectangle 0.5,0.5 359.5,43.5 10,10' \
          PNG32:entry.png

        magick -size 14x14 xc:none \
          -fill '${palette.blue}' -stroke none \
          -draw 'circle 7,7 7,1' \
          PNG32:bullet.png

        # Lock glyph on the left of the dialog.
        magick -size 28x28 xc:none \
          -fill none -stroke '${palette.muted}' -strokewidth 2.5 \
          -draw 'path "M 8,13 L 8,9 A 6,6 0 0 1 20,9 L 20,13"' \
          -fill '${palette.surface}' -stroke '${palette.border}' -strokewidth 1 \
          -draw 'roundrectangle 4,12 24,26 5,5' \
          -fill '${palette.blue}' -stroke none \
          -draw 'circle 14,19 14,16' \
          PNG32:lock.png

        # Dialog panel behind lock + entry; mostly opaque so the prompt stays
        # readable over any wallpaper text/logo.
        magick -size 480x150 xc:none \
          -fill 'rgba(${lib.removePrefix "#" palette.surface},0.94)' \
          -stroke '${palette.border}' -strokewidth 1 \
          -draw 'roundrectangle 0.5,0.5 479.5,149.5 18,18' \
          PNG32:box.png

        # Subtle wordmark under the spinner.
        magick -background none -fill '${palette.fg}' -font "$font" \
          -pointsize 24 -kerning 6 label:'NixOS' -trim +repage \
          PNG32:watermark.png

        # One blue arc on a selection-coloured ring, rotated over $frameCount
        # frames. two-step picks a frame from the elapsed time, so this is the
        # only animation the theme needs.
        i=1
        while [ "$i" -le "$frameCount" ]; do
          angle=$(( (i - 1) * frameStep ))
          end=$(( angle + 70 ))
          magick -size 64x64 xc:none \
            -fill none -stroke '${palette.selection}' -strokewidth 5 \
            -draw 'circle 32,32 32,7' \
            -stroke '${palette.blue}' -strokewidth 5 \
            -draw "arc 7,7 57,57 $angle,$end" \
            "PNG32:throbber-$(printf '%04d' "$i").png"
          i=$((i + 1))
        done
      '';

  themeFile = pkgs.writeText "onedark.plymouth" ''
    [Plymouth Theme]
    Name=One Dark
    Description=One Dark gradient, blue spinner and progress bar
    ModuleName=two-step

    [two-step]
    Font=DejaVu Sans 14
    TitleFont=DejaVu Sans 24
    ImageDir=@IMAGE_DIR@
    HorizontalAlignment=0.5
    VerticalAlignment=0.38
    ProgressBarHorizontalAlignment=0.5
    ProgressBarVerticalAlignment=0.62
    ProgressBarWidth=420
    ProgressBarHeight=5
    WatermarkHorizontalAlignment=0.5
    WatermarkVerticalAlignment=0.52
    DialogHorizontalAlignment=0.5
    DialogVerticalAlignment=0.55
    TitleHorizontalAlignment=0.5
    TitleVerticalAlignment=0.3
    Transition=none
    TransitionDuration=0.0
    BackgroundStartColor=${hex palette.deep}
    BackgroundEndColor=${hex palette.bg}
    ProgressBarBackgroundColor=${hex palette.selection}
    ProgressBarForegroundColor=${hex palette.blue}
    ConsoleLogTextColor=${hex palette.fg}
    ConsoleLogBackgroundColor=0x00000000
    MessageBelowAnimation=true
    DialogClearsFirmwareBackground=false

    [boot-up]
    UseEndAnimation=false
    UseProgressBar=true
    UseAnimation=true

    [shutdown]
    UseEndAnimation=false
    UseProgressBar=false
    UseAnimation=true

    [reboot]
    UseEndAnimation=false
    UseProgressBar=false
    UseAnimation=true

    [updates]
    SuppressMessages=true
    UseProgressBar=true
    UseAnimation=false
    ProgressBarShowPercentComplete=true
    Title=Installing updates...
    SubTitle=Do not turn off your computer

    [system-upgrade]
    SuppressMessages=true
    UseProgressBar=true
    UseAnimation=false
    ProgressBarShowPercentComplete=true
    Title=Upgrading system...
    SubTitle=Do not turn off your computer

    [firmware-upgrade]
    SuppressMessages=true
    UseProgressBar=true
    UseAnimation=false
    ProgressBarShowPercentComplete=true
    Title=Upgrading firmware...
    SubTitle=Do not turn off your computer

    [system-reset]
    SuppressMessages=true
    UseProgressBar=true
    UseAnimation=false
    ProgressBarShowPercentComplete=true
    Title=Resetting system...
    SubTitle=Do not turn off your computer
  '';
in
pkgs.runCommand "onedark-plymouth"
  {
    # The initrd copies the theme directory and rewrites the store path prefix,
    # so the ImageDir written here is a normal store path.
    passthru = {
      inherit assets;
      themeName = "onedark";
    };
  }
  ''
    themeDir="$out/share/plymouth/themes/onedark"
    mkdir -p "$themeDir"
    cp -r ${assets}/. "$themeDir/"
    cp ${themeFile} "$themeDir/onedark.plymouth"
    substituteInPlace "$themeDir/onedark.plymouth" \
      --replace-fail '@IMAGE_DIR@' "$themeDir"
  ''
