{ inputs, pkgs, ... }:

let
  # greetd swallows the graphical session's stdio, so a compositor that dies
  # before its session target starts leaves no journal trace. Wrap the binary
  # to capture the session environment and the child's output on the next
  # login. The one-second delay also covers the greeter releasing DRM master.
  mangoSessionWrapper = pkgs.writeShellScript "mango-session-wrapper" ''
    # The HM module validates the generated config with `mango -c FILE -p`;
    # keep those invocations transparent (no logging, inherited stdio).
    if [ "$#" -gt 0 ]; then
      exec "$0"-real "$@"
    fi
    log="''${XDG_STATE_HOME:-$HOME/.local/state}/mango-session/launch.log"
    mkdir -p "$(dirname "$log")" 2>/dev/null || exec "$0"-real "$@"
    {
      echo "=== mango launch $(date -Is 2>/dev/null || date) uid=$(id -u) pid=$$"
      echo "WAYLAND_DISPLAY=''${WAYLAND_DISPLAY:-unset} XDG_RUNTIME_DIR=''${XDG_RUNTIME_DIR:-unset} XDG_SESSION_ID=''${XDG_SESSION_ID:-unset} XDG_SESSION_TYPE=''${XDG_SESSION_TYPE:-unset} DISPLAY=''${DISPLAY:-unset}"
      id
      loginctl show-session "''${XDG_SESSION_ID:-0}" -p Type -p Seat -p Active -p Display 2>&1
      ls -la /dev/dri/ 2>&1
    } >> "$log" 2>&1
    sleep 1
    "$0"-real "$@" >> "$log" 2>&1
    rc=$?
    echo "=== exit $rc" >> "$log"
    exit "$rc"
  '';

  # Keep Mango's locked wlroots/scenefx package set; only patch its blur sampler.
  scenefx =
    inputs.mango.inputs.scenefx.packages.${pkgs.stdenv.hostPlatform.system}.default.overrideAttrs
      (old: {
        patches = (old.patches or [ ]) ++ [ ../mango/scenefx-blur-level-clamp.patch ];
      });
in
{
  imports = [ inputs.mango.nixosModules.mango ];

  programs.mango = {
    enable = true;
    # Session services have no logind scope of their own. Import the
    # greetd-provided session ID in Mango's early C hook, before it starts the
    # session target.
    # This same list is cleared on exit; no ID is captured at Nix evaluation.
    package =
      (inputs.mango.packages.${pkgs.stdenv.hostPlatform.system}.mango.override {
        inherit scenefx;
      }).overrideAttrs
        (old: {
          patches = (old.patches or [ ]) ++ [ ../mango/r52-center-rule-sized-floats.patch ];
          # Upstream's flake names every build "nightly"; pin the real release
          # so store paths and generation diffs are readable. The tag is pinned
          # in flake.nix.
          version = "0.19.7";
          __intentionallyOverridingVersion = true;
          passthru = (old.passthru or { }) // {
            barBlurScenefx = scenefx;
          };
          postPatch = (old.postPatch or "") + ''
            substituteInPlace src/main.c \
              --replace-fail '"XDG_SESSION_TYPE",' '"XDG_SESSION_TYPE", "XDG_SESSION_ID",'
            grep -F '"XDG_SESSION_TYPE", "XDG_SESSION_ID",' src/main.c
            grep -Fq 'R52: an explicit rule size also declares a centered role' src/manage/client.c
          '';
          postInstall = (old.postInstall or "") + ''
            mv $out/bin/mango $out/bin/mango-real
            cp ${mangoSessionWrapper} $out/bin/mango
            chmod +x $out/bin/mango
          '';
        });
  };

  # mango's module turns on services.graphical-desktop, and
  # nixos/modules/services/misc/graphical-desktop.nix then sets
  # `services.speechd.enable = lib.mkDefault true`. That drags in
  # speech-dispatcher and, behind it, mbrola-voices -- 630 MB of text-to-speech
  # voice data for a screen reader nothing here uses. It is a mkDefault, so one
  # plain assignment reclaims it.
  #
  # The only thing that stops working is "read aloud" in browsers. Flip this
  # back if that is ever wanted.
  services = {
    speechd.enable = false;

  };

  # Portal packages are composed upstream; session support deduplicates the
  # generated D-Bus service directories without replacing the portal list.
}
