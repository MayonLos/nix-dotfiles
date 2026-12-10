{ inputs, ... }:
{
  perSystem =
    { system, ... }:
    {
      # Host instantiation and every consumer share this single per-system
      # instance. 26.11 stable carries every package the host used to pull
      # from a separate nixpkgs-unstable instance, so the second channel was
      # removed rather than kept as a one-package exception set.
      _module.args.pkgs = import inputs.nixpkgs {
        inherit system;
        config = {
          allowUnfree = true;
          # gtk2 is deprecated in 26.11 (removal planned for 27.05) and is
          # marked through meta.problems, which Home Manager's fcitx5 module
          # still probes as if it were meta.broken. The repository keeps
          # GTK2 theming for legacy applications, so continue with a warning
          # instead of failing every evaluation that enables the input method.
          problems.handlers."gtk+".broken = "warn";
          # Zotero 10.0.10 pins the upstream Firefox ESR 140 binary as its
          # runtime; that ESR line reached end-of-life, so 26.11 marks it
          # insecure. Keep the application while nixpkgs ships this Zotero
          # release, and drop the permit as soon as stable Zotero moves to a
          # supported Firefox runtime.
          permittedInsecurePackages = [
            "firefox-esr-140-bin-unwrapped-140.17.0esr"
          ];
        };
        overlays = [
          (final: previous: {
            gamemode = import ../packages/gamemode {
              inherit (previous) gamemode;
              inherit (final) runCommandCC;
            };
            # tumbler 4.20.2 installs D-Bus service files named after the Xfce
            # vendor prefix while the bus name is org.freedesktop.thumbnails.*;
            # dbus-broker warns about every mismatch. Rename the files only.
            tumbler = previous.tumbler.overrideAttrs (old: {
              postInstall = (old.postInstall or "") + ''
                for n in Cache1 Manager1 Thumbnailer1; do
                  mv "$out/share/dbus-1/services/org.xfce.Tumbler.$n.service" \
                    "$out/share/dbus-1/services/org.freedesktop.thumbnails.$n.service"
                done
              '';
            });
            # 26.11's qq 3.2.34 recipe signs the official CDN URL at build
            # time, but QQ has already removed that object (the signed URL
            # returns 404). Reuse the same signing recipe against the last
            # release the unstable channel carried; drop this override once
            # the stable recipe fetches successfully again.
            qq = previous.qq.overrideAttrs (_: {
              version = "3.2.35-2026-11-03";
              src =
                final.runCommandLocal "QQ_3.2.35_261103_amd64_01.deb"
                  {
                    outputHash = "sha256-feA4YjJ6u9FtonEwQTaYyVF3grJxlK/Fk7w6v5tV+aw=";
                    outputHashMode = "flat";
                    nativeBuildInputs = [
                      final.curl
                      final.jq
                      final.cacert
                    ];
                    url = "https://qqdl.gtimg.cn/qqfile/QQNTV2/9.9.37/release/816b3c79/QQ_3.2.35_261103_amd64_01.deb";
                  }
                  ''
                    signedUrl=$(
                      ${final.curl}/bin/curl -fsS --retry 3 --connect-timeout 15 --max-time 60 \
                        -X POST "https://im.qq.com/http2rpc/gotrpc/noauth/trpc.qqntv2.urlsign.UrlSign/GetSign" \
                        -H "Content-Type: application/json" \
                        -H 'x-oidb: {"uint32_command":"0x9b8e","uint32_service_type":1}' \
                        --data "$(printf '{"url":"%s"}' "$url")" \
                      | ${final.jq}/bin/jq -er '.data.url'
                    )
                    ${final.curl}/bin/curl -fL --retry 3 -o "$out" "$signedUrl"
                  '';
            });
          })
          (final: _: {
            # Local programs have a separate public entry; local remains upstream aliases.
            bilitui = import ../packages/bilitui { pkgs = final; };
            mayonTui = import ../packages/mayon-tui { pkgs = final; };
            mayonVoice = import ../packages/mayon-voice { pkgs = final; };
            # Aliases preserve upstream derivations and their pinned build caches.
            local = {
              # Upstream v0.2.6 source plus repository patches (Mango window
              # rectangles, physical pixel grid, config recovery, One Dark).
              # rust-toolchain.toml pins 1.99.1, which is the stable channel's
              # rustc version; system libraries also come from `final`.
              mark-shot = import ../packages/mark-shot {
                pkgs = final;
                inherit (final) rustc cargo;
              };
              inherit (inputs.llm-agents.packages.${system})
                dsh
                herdr
                # Google Antigravity desktop (`antigravity`) and CLI (`agy`).
                antigravity-hub
                antigravity-cli
                ;
            };
          })
        ];
      };
    };
}
