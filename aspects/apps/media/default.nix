_: {
  den.aspects.media = { user, ... }: {
    homeManager = { pkgs, ... }: {
      imports = [
        (import ./mpv.nix { palette = user.appearance; })
        (import ./musicfox.nix { palette = user.appearance; })
        (import ./obs-studio.nix { palette = user.appearance; })
        (import ./audacity.nix { palette = user.appearance; })
        ./blender.nix
        (import ./images.nix { palette = user.appearance; })
      ];
      xdg.mimeApps.enable = true;
      xdg.mimeApps.defaultApplications = {
        "video/mp4" = [ "mpv.desktop" ];
        "video/x-matroska" = [ "mpv.desktop" ];
        "video/webm" = [ "mpv.desktop" ];
        "video/x-msvideo" = [ "mpv.desktop" ];
        "video/mpeg" = [ "mpv.desktop" ];
        "video/ogg" = [ "mpv.desktop" ];
        "video/x-flv" = [ "mpv.desktop" ];
        "video/quicktime" = [ "mpv.desktop" ];
      };
      home.packages = with pkgs; [
        ffmpeg
        yt-dlp
        streamlink
        wl-screenrec
        bilitui
        gimp
        inkscape
        imagemagick
      ];
    };
  };
}
