{ inputs, ... }:
{
  perSystem =
    { system, ... }:
    {
      # Host instantiation and every consumer share this single per-system
      # instance. 26.11 stable carries every package the host used to pull
      # from a separate root nixpkgs-unstable input, so that input was removed.
      # `llm-agents` still brings its own transitive unstable nixpkgs by design
      # (its prebuilt cache depends on that pin; see flake.nix).
      _module.args.pkgs = import inputs.nixpkgs {
        inherit system;
        config = {
          allowUnfree = true;
          # gtk2 is deprecated in 26.11 (removal planned for 27.05) and is
          # marked through meta.problems, which Home Manager's fcitx5 module
          # still probes as if it were meta.broken. The repository keeps GTK2
          # colour roles for legacy toolkits (and MATLAB probes the toolkit), so
          # continue with a warning instead of failing every evaluation that
          # enables the input method. GTK2 theme packages themselves are gone.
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
            # nixpkgs' Tesseract wrapper defaults to all language data
            # (~1 GiB). Screenshot OCR and OCRmyPDF need English, Simplified
            # Chinese and OSD (for OCRmyPDF's rotation support), so share one
            # trimmed build between them.
            tesseractOcr = previous.tesseract5.override {
              enableLanguages = [
                "eng"
                "chi_sim"
                "osd"
              ];
            };
            # jdtls hard-codes a Java 25 executable path. Reuse the Temurin 25
            # JDK that lib/java.nix already installs instead of a second OpenJDK.
            jdt-language-server = previous.jdt-language-server.override {
              jdk25 = final.javaPackages.compiler.temurin-bin.jdk-25;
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
            # Noctalia 5.7.0 (2026-12-08) and Greeter 1.7.2 (2026-12-02) landed
            # after 26.11 froze at 5.6.0/1.7.1. Both are small Meson builds, so
            # override the stable recipes with the release tags instead of
            # adding another nixpkgs instance. The greeter release waits for a
            # display GPU held by another DRM master, which is the handoff
            # stall behind the compositor startup EBUSY burst. Upstream test
            # suites are skipped (they build against newer test-only deps); the
            # install check still runs the packaged binaries.
            noctalia = previous.noctalia.overrideAttrs (_: {
              version = "5.7.0";
              src = final.fetchFromGitHub {
                owner = "noctalia-dev";
                repo = "noctalia";
                tag = "v5.7.0";
                hash = "sha256-cYii5OGvs1KscSM72T1zr0BuTxSM6OyaRiGtIzCTwxs=";
              };
              doCheck = false;
            });
            noctalia-greeter = previous.noctalia-greeter.overrideAttrs (_: {
              version = "1.7.2";
              src = final.fetchFromGitHub {
                owner = "noctalia-dev";
                repo = "noctalia-greeter";
                tag = "v1.7.2";
                hash = "sha256-Hjn3k+JTBRZ7vXgnxw2tZkDrAMn65BHLzw8M1KjBKxM=";
              };
              doCheck = false;
            });
          })
          (final: _: {
            # Noctalia's native Wayland file manager. The flake input follows
            # this host's nixpkgs (see flake.nix), so this is a source build
            # against the same glibc/EGL/GTK stack, not a second package set.
            luciole = inputs.luciole.packages.${system}.default;
            # Local programs have a separate public entry; local remains upstream aliases.
            bilitui = import ../packages/bilitui { pkgs = final; };
            mayonTui = import ../packages/mayon-tui { pkgs = final; };
            mayonVoice = import ../packages/mayon-voice { pkgs = final; };
            # Aliases preserve upstream derivations and their pinned build caches.
            local = {
              # Upstream v0.2.6 source plus repository patches (physical pixel
              # grid, config recovery, One Dark, OCR runtime cache validation).
              # Window detection has no Umbriel backend, so window snapping is
              # unavailable there.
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
