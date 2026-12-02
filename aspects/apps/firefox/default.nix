{
  den.aspects.firefox = { user, ... }: {
    homeManager =
      {
        lib,
        pkgs,
        ...
      }:
      let
        firefoxWithManagedThemeAndExtensions = pkgs.firefox.override {
          extraPolicies = {
            ExtensionSettings = {
              # These synchronized theme add-ons override Firefox's dark theme.
              "{74da71cc-4d66-48f5-95d1-1f017f18ffab}".installation_mode = "blocked";
              "{443bf4af-0884-4c22-886b-21f936e899df}".installation_mode = "blocked";
              "{7efc2a80-496f-49b1-88db-4ddd7d312757}".installation_mode = "blocked";
              "{894e1fa0-bfe2-4ee8-ad01-6e9ff4092ad0}".installation_mode = "blocked";
              # The cleanup audit's two browser-side recommendations: paper
              # collection (Zotero) and content blocking. install_url pulls the
              # signed latest XPI from AMO on first start, so a fresh profile
              # needs network once; the extensions update themselves afterwards.
              "uBlock0@raymondhill.net" = {
                installation_mode = "force_installed";
                install_url = "https://addons.mozilla.org/firefox/downloads/latest/ublock-origin/latest.xpi";
              };
              "zotero@chnm.gmu.edu" = {
                installation_mode = "force_installed";
                install_url = "https://addons.mozilla.org/firefox/downloads/latest/zotero-connector/latest.xpi";
              };
            };
          };
          extraPrefs = ''
            lockPref("extensions.activeThemeID", "firefox-compact-dark@mozilla.org");
            lockPref("widget.use-xdg-desktop-portal.file-picker", 1);
          '';
        };
        firefoxChrome = pkgs.writeText "firefox-userChrome-fallback.css" (
          builtins.replaceStrings
            [
              "{{ colors.onedark_bg_value.default.hex }}"
              "{{ colors.onedark_surface_value.default.hex }}"
              "{{ colors.onedark_deep_value.default.hex }}"
              "{{ colors.onedark_selection_value.default.hex }}"
              "{{ colors.onedark_border_value.default.hex }}"
              "{{ colors.onedark_bright_fg_value.default.hex }}"
              "{{ colors.onedark_fg_value.default.hex }}"
              "{{ colors.onedark_muted_value.default.hex }}"
              "{{ colors.onedark_blue_value.default.hex }}"
              "{{ colors.onedark_black_value.default.hex }}"
            ]
            [
              user.appearance.bg
              user.appearance.surface
              user.appearance.deep
              user.appearance.selection
              user.appearance.border
              user.appearance.brightFg
              user.appearance.fg
              user.appearance.muted
              user.appearance.blue
              user.appearance.black
            ]
            (builtins.readFile ./resources/userChrome.css)
        );
      in
      {
        xdg.mimeApps.enable = true;
        xdg.mimeApps.defaultApplications = {
          "x-scheme-handler/about" = [ "firefox.desktop" ];
          "x-scheme-handler/unknown" = [ "firefox.desktop" ];
        };
        home.packages = [ firefoxWithManagedThemeAndExtensions ];
        # Guarded so the assertion below is the error a null appearance
        # produces; an unguarded definition would dereference null first.
        home.activation.seedFirefoxProfileUi = lib.mkIf (user.appearance != null) (
          lib.hm.dag.entryAfter [ "writeBoundary" ] ''
            # The seed is a pure function of the rendered stylesheet and the
            # profile files it may update. Cache those inputs so an unchanged
            # profile does not pay for a Python start (and a cold profile
            # prefs.js read) on every activation; any Firefox preference,
            # managed block or profile change invalidates the cache.
            state_dir="''${XDG_STATE_HOME:-$HOME/.local/state}/nix-dotfiles/activation"
            stamp="$state_dir/firefox-ui"
            want='${builtins.hashString "sha256" "${firefoxChrome}${./resources}"}'
            profile_root="''${XDG_CONFIG_HOME:-$HOME/.config}/mozilla/firefox"
            profile_inputs() {
              {
                ${pkgs.findutils}/bin/find "$profile_root" -maxdepth 3 -type f \
                  \( -name profiles.ini -o -name prefs.js -o -name user.js \
                  -o -name userChrome.css -o -name userContent.css \) \
                  -exec ${pkgs.coreutils}/bin/sha256sum {} + 2>/dev/null || true
              } | LC_ALL=C ${pkgs.coreutils}/bin/sort || true
            }
            before="$(profile_inputs)"
            if [ -n "$before" ] && [ -f "$stamp" ] \
              && [ "$(${pkgs.coreutils}/bin/cat "$stamp")" = "$want|$before" ]; then
              :
            else
              run ${pkgs.python3}/bin/python3 ${./resources}/seed-firefox-ui.py ${firefoxChrome}
              after="$(profile_inputs)"
              if [ -n "$after" ] && [ -z "''${DRY_RUN:-}" ]; then
                run ${pkgs.coreutils}/bin/mkdir -p "$state_dir"
                printf '%s\n' "$want|$after" > "$stamp"
              fi
            fi
          ''
        );
        assertions = [
          {
            assertion = user.appearance != null;
            message = "Select an appearance for the Firefox browser chrome fallback";
          }
        ];
      };
  };
}
