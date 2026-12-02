{
  pkgs,
  home,
  appearance,
  ...
}:
let
  thunderbird = home.programs.thunderbird.package;
  thunderbirdActivation = pkgs.writeText "thunderbird-ui-activation" home.home.activation.seedThunderbirdUi.data;
  vesktopActivation = pkgs.writeText "vesktop-ui-activation" home.home.activation.seedVesktopTheme.data;
  python = pkgs.python3.withPackages (p: [ p.tinycss2 ]);
  wechat = pkgs.lib.findFirst (
    package: (package.name or "") == "wechat-with-fcitx-ibus"
  ) (throw "communication: selected home.packages lacks the WeChat IME wrapper") home.home.packages;
in
# The feature README lists these clients as installed outputs; keep that promise
# so an accidental package-list edit fails evaluation instead of shipping.
assert home.programs.thunderbird.enable;
assert builtins.elem (pkgs.vesktop.override { withSystemVencord = true; }) home.home.packages;
assert builtins.any (package: (package.name or "") == "qq-with-pipewire") home.home.packages;
{
  communication-thunderbird-ui =
    pkgs.runCommand "communication-thunderbird-ui-check"
      {
        nativeBuildInputs = [ python ];
      }
      ''
        fallback_css="$(python3 - ${thunderbirdActivation} <<'PYTHON'
        import shlex, sys
        from pathlib import Path
        commands = [shlex.split(line) for line in Path(sys.argv[1]).read_text().splitlines()]
        paths = [words[index + 1] for words in commands for index, word in enumerate(words[:-1])
                 if word.endswith("/seed-thunderbird-ui.py")]
        assert len(paths) == 1, "Missing or ambiguous Thunderbird seed command"
        print(paths[0])
        PYTHON
        )"
        export TMPDIR="$PWD/tmp"
        mkdir -p "$TMPDIR"
        python3 ${./resources}/test_thunderbird_ui.py "$fallback_css"
        touch "$out"
      '';
  communication-portal-config = pkgs.runCommand "communication-portal-config-check" { } ''
    grep -Fq 'widget.use-xdg-desktop-portal.file-picker", 1' \
      ${thunderbird}/lib/thunderbird/mozilla.cfg
    touch "$out"
  '';
  communication-wechat-ime = pkgs.runCommand "communication-wechat-ime-check" { } ''
    # Execute the selected launcher's actual shell logic with only its final
    # application target replaced, so checks never start or log into WeChat.
    cat > probe <<'PROBE'
    #!${pkgs.runtimeShell}
    printf '%s\n' "$QT_QPA_PLATFORM" "$QT_IM_MODULE" "$IBUS_USE_PORTAL" "$#" "$@"
    PROBE
    chmod +x probe
    substitute ${wechat}/bin/wechat launcher \
      --replace-fail '${pkgs.unstable.wechat}/bin/wechat' "$PWD/probe"
    chmod +x launcher
    QT_QPA_PLATFORM=wayland QT_IM_MODULE=fcitx IBUS_USE_PORTAL=0 \
      ./launcher 'weixin://example?a=1&b=2' 'argument with spaces' "" > actual
    printf '%s\n' xcb ibus 1 3 'weixin://example?a=1&b=2' 'argument with spaces' "" > expected
    cmp expected actual
    ./launcher > actual-empty
    printf '%s\n' xcb ibus 1 0 > expected-empty
    cmp expected-empty actual-empty

    # Comparing the full file also protects icons, MIME/URL handlers, field
    # codes and translated metadata when the underlying package changes.
    substitute ${pkgs.unstable.wechat}/share/applications/wechat.desktop expected.desktop \
      --replace-fail 'Exec=wechat ' 'Exec=${wechat}/bin/wechat '
    cmp expected.desktop ${wechat}/share/applications/wechat.desktop
    grep -Fxq 'Exec=${wechat}/bin/wechat %U' ${wechat}/share/applications/wechat.desktop
    test -d ${wechat}/share/icons
    touch "$out"
  '';
  # The QuickCSS block is rendered from the declared palette and merged into the
  # existing Vencord QuickCSS file by activation. Run the real seed script
  # against synthetic Vesktop data directories and parse both the template and
  # the artifact that activation actually passes to it.
  communication-vesktop-ui =
    pkgs.runCommand "communication-vesktop-ui-check"
      {
        nativeBuildInputs = [ python ];
      }
      ''
        quick_css="$(python3 - ${vesktopActivation} <<'PYTHON'
        import shlex
        import sys
        from pathlib import Path

        commands = [shlex.split(line) for line in Path(sys.argv[1]).read_text().splitlines()]
        paths = [
            words[index + 1].rstrip(";")
            for words in commands
            for index, word in enumerate(words[:-1])
            if word.endswith("/seed-vesktop-ui.py")
        ]
        assert len(paths) == 1, "Missing or ambiguous Vesktop seed command"
        print(paths[0])
        PYTHON
        )"
        test -f "$quick_css"
        export PALETTE_JSON='${builtins.toJSON appearance}'
        VESKTOP_TEMPLATE=${./resources/vesktop-quickcss.css} \
        VESKTOP_CSS="$quick_css" \
          python3 ${./resources}/test_vesktop_ui.py
        touch "$out"
      '';
}
