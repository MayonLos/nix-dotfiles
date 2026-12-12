{
  pkgs,
  config,
  lib,
  hostFacts,
  ...
}:

let
  # X clients get physical pixels, not logical ones, so each has to be told
  # 96 x 1.5 = 144 DPI itself -- nothing scales them afterwards.
  #
  # The original measurement was taken under niri + xwayland-satellite: QQ's
  # window was 1251x1498 X pixels against the 834x999 logical size niri
  # reported, exactly 1.5x (`xwininfo -root -tree` vs `niri msg windows`,
  # 2026-08-21). A measurement on this 2560x1600/1.5 panel (2026-09-18) found
  # the opposite failure with Xwayland left at its default: the X root
  # reported the *logical* size (`xdpyinfo`: 1707x1067 = 2560/1.5) and every
  # X surface was stretched 1.5x onto the panel, which is why X11 clients --
  # Steam most visibly -- rendered soft. The session config therefore sets
  # `xwayland_native_resolution = true` (aspects/desktop/umbriel-session/home.nix),
  # so X windows get physical-pixel buffers presented 1:1 (measured with an
  # xclock: 936x1010 logical vs 1392x1503 X-side, ratio 1.49).
  #
  # That makes this file load-bearing well beyond fcitx5: under 1:1
  # presentation an X client is *small* until it scales itself, and Xft.dpi is
  # how it learns to. The two settings are a pair -- do not remove one without
  # the other. Re-check with `xwininfo -root -tree`.
  #
  # Home Manager writes ~/.Xresources but only merges it into a running server
  # when DISPLAY happens to be set in the activation environment
  # (home-manager/modules/xresources.nix), which it never is under
  # `nixos-rebuild`. Its other delivery path, xsession.profileExtra, belongs to
  # startx and the Wayland session launcher does not source it. The result was a completely empty
  # resource database — `xrdb -query` printed nothing — which is why fcitx5's
  # X11 candidate window stayed at 96 DPI while everything on Wayland was fine.
  xrdbMerge = pkgs.writeShellScript "xrdb-merge-xresources" ''
    # The compositor starts its built-in Xwayland lazily, so the X server need not have
    # answered when this session unit first runs.
    for _ in $(seq 50); do
      if ${lib.getExe pkgs.xrdb} -merge ${config.xresources.path}; then
        # Pyglet/ManimGL inherits the X11 root cursor. The compositor seeds that cursor
        # with an output-scaled bitmap, unlike clients loading Xcursor.size.
        # The earlier 24px-theme measurement found a mismatched 32px root;
        # reload after xrdb so the current shared theme/size owns the root too.
        # That historical measurement does not describe Bibata at size 32.
        ${lib.getExe pkgs.xsetroot} -cursor_name left_ptr
        exit $?
      fi
      sleep 0.2
    done
    echo "xrdb: no X server answered on DISPLAY=$DISPLAY after 10s" >&2
    exit 1
  '';

  mkGraphicalService = import ../../../lib/service.nix;
in
{
  # 2560x1600 at the 1.5 session scale. Consumed by fcitx5's X11 candidate window
  # (which needs PerScreenDPI=False in input-method.nix to look at it at
  # all) and by any other X client that reads Xft.dpi.
  xresources.properties."Xft.dpi" = hostFacts.display.x11Dpi;

  systemd.user.services.xrdb-merge = mkGraphicalService {
    target = config.nixDotfiles.graphicalSessionTargets;
    description = "Merge ~/.Xresources into the selected X server";
    service = {
      Type = "oneshot";
      RemainAfterExit = true;
      ExecStart = "${xrdbMerge}";
    };
  };
}
