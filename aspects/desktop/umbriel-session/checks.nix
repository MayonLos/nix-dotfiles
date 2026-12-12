{
  pkgs,
  lib,
  home,
  nixos,
  ...
}:
let
  umbriel = nixos.programs.umbriel.package;
  configToml = home.xdg.configFile."umbriel/config.toml".source;
  keysData = home.xdg.configFile."keys-mayon/bindings.json".source;
  noctalia = home.systemd.user.services.noctalia;
  sessionPackages = nixos.services.displayManager.sessionPackages;
in
assert nixos.programs.umbriel.enable;
assert nixos.programs.xwayland.enable;
assert !(nixos.programs.mango.enable or false);
assert builtins.elem umbriel sessionPackages;
assert !(builtins.any (package: lib.hasPrefix "mango" package.name) sessionPackages);
# The only graphical session must join the generic session target; the shared
# session services attach to exactly that target.
assert home.nixDotfiles.graphicalSessionTargets == [ "graphical-session.target" ];
assert builtins.elem "graphical-session.target" noctalia.Install.WantedBy;
assert !(home.systemd.user.targets ? mango-session);
# greetd still starts the configured Noctalia Greeter, which discovers the
# Umbriel wayland-sessions entry installed by the NixOS module.
assert nixos.services.greetd.enable;
assert
  builtins.match ".*noctalia-greeter-session.*" nixos.services.greetd.settings.default_session.command
  != null;
assert
  pkgs.lib.toList nixos.xdg.portal.config.umbriel."org.freedesktop.impl.portal.FileChooser"
  == [ "luciole;gtk" ];
{
  umbriel-session =
    pkgs.runCommand "umbriel-session-check"
      {
        nativeBuildInputs = [
          pkgs.gnugrep
          pkgs.python3
        ];
        inherit configToml keysData;
      }
      ''
        test -x ${umbriel}/bin/start-umbriel
        test -x ${umbriel}/bin/umbriel
        test -f ${umbriel}/share/wayland-sessions/umbriel.desktop
        grep -Fx 'Name=Umbriel' ${umbriel}/share/wayland-sessions/umbriel.desktop
        grep -F 'Exec=${umbriel}/bin/start-umbriel' ${umbriel}/share/wayland-sessions/umbriel.desktop
        test -f ${umbriel}/share/umbriel/config.toml
        test -f ${configToml}
        ${umbriel}/bin/umbriel config validate -c ${configToml}
        grep -Fx 'DBusName=org.freedesktop.impl.portal.desktop.umbriel' \
          ${nixos.programs.umbriel.portalPackage}/share/xdg-desktop-portal/portals/*.portal

        python3 - "$configToml" "$keysData" <<'PY'
        import json, sys, tomllib

        config_path, keys_path = sys.argv[1:]
        with open(config_path, "rb") as fh:
            config = tomllib.load(fh)
        errors = []

        def want(condition, message):
            if not condition:
                errors.append(message)

        bindings = config["keybinds"]
        expected = {
            "Alt+Space": "spawn noctalia msg panel-toggle launcher",
            "Super+Return": "spawn workspace-terminal",
            "Super+E": "spawn workspace-files",
            "Super+B": "spawn workspace-browser",
            "Super+Alt+H": "spawn herdr-terminal",
            "Super+Q": "window-close",
            "Super+F1": "cheatsheet-toggle",
            "Super+Shift+Escape": "spawn noctalia msg panel-toggle session",
            "Super+Alt+L": "spawn noctalia msg session lock",
            "Super+V": "spawn noctalia msg panel-toggle clipboard",
            "Super+W": "spawn noctalia msg panel-toggle wallpaper",
            "Super+0": "overview-toggle",
            "Super+Tab": "window-focus-last",
            "Super+1": "workspace-switch 1",
            "Super+9": "workspace-switch 9",
            "Super+Shift+1": "window-move-to-workspace 1",
            "Super+Space": "window-toggle-floating",
            "Super+F": "window-toggle-maximize",
            "Super+Shift+F": "window-toggle-fullscreen",
            "Super+M": "window-toggle-maximize-to-edges",
            "Super+Comma": "window-consume-left",
            "Super+Period": "window-consume-right",
            "Super+R": "workspace-set-layout toggle",
            "Super+Shift+Space": "window-move-to-scratchpad",
            "Super+Ctrl+Tab": "scratchpad-focus-next",
            "Super+H": "window-minimize",
            "Print": "spawn mark-shot",
            "Ctrl+Print": "spawn noctalia msg screenshot-fullscreen",
            "Shift+Print": "spawn mark-shot --scroll",
            "Super+Print": "spawn ocr-region",
            "Super+Shift+Print": "spawn ocr-screen",
            "Super+Shift+N": "spawn headset-mic toggle",
            "XF86AudioRaiseVolume": "spawn noctalia msg volume-up",
            "XF86AudioMute": "spawn noctalia msg volume-mute",
            "XF86MonBrightnessUp": "spawn noctalia msg brightness-up",
            "XF86AudioPlay": "spawn noctalia msg media toggle",
        }
        def action_of(value):
            return value["action"] if isinstance(value, dict) else value

        for chord, action in expected.items():
            want(
                action_of(bindings.get(chord)) == action,
                f"keybind {chord} is {bindings.get(chord)!r}, expected {action!r}",
            )
        want(
            isinstance(bindings.get("Super+Shift+XF86Assistant"), dict)
            and "release" in bindings["Super+Shift+XF86Assistant"],
            "the voice-input release binding is missing",
        )
        want(len(bindings) == 97, f"Umbriel keybind count drifted to {len(bindings)}")
        for chord, action in bindings.items():
            text = action if isinstance(action, str) else json.dumps(action)
            want("mango" not in text.lower() and "mmsg" not in text.lower(), f"keybind {chord} still uses Mango")
        # A single display section keyed by the connector keeps the panel
        # configuration stable regardless of the EDID identity spelling.
        general = config["general"]
        want(general["mod_key"] == "Super", "the modifier key must stay Super")
        want(general["xwayland"] is True, "Xwayland must stay enabled")
        outputs = config["output"]
        want(list(outputs) == ["eDP-1"], f"unexpected output sections: {list(outputs)}")
        output = outputs["eDP-1"]
        want(output["scale"] == 1.5, f"output scale is {output['scale']!r}, expected 1.5")
        want(output["workspaces"] == 9, "workspace count drifted")
        want(config["layout"]["mode"] == "scrolling", "layout must stay scrolling")
        want(config["layout"]["gap"] == 12, "inner gap drifted")
        rules = config["window_rule"]
        want(
            any("luciole-chooser" in rule["match"]["app_id"] for rule in rules),
            "the Luciole chooser float rule is missing",
        )
        want(
            any(rule["match"]["app_id"].startswith("^mayon-") for rule in rules),
            "the scratch-tool float/size rule is missing",
        )

        # The keys export must cover every configured binding (release rows
        # included) so `mayon-tools keys` cannot silently drop a shortcut.
        with open(keys_path, "r", encoding="utf-8") as fh:
            export = json.load(fh)
        want(export["version"] == 1, "keys export version drifted")
        rows = export["bindings"]
        want(len(rows) == len(bindings), "keys export does not cover every configured binding")
        want(all(row["mode"] == "default" for row in rows), "keys export must stay in the default mode")
        want(
            sum(1 for row in rows if row["kind"] == "bindr") == 1,
            "keys export must carry exactly the voice-input release binding",
        )
        for row in rows:
            want(row["raw"].count(",") >= 2, f"malformed keys row: {row['raw']}")
            want("Mango" not in row["raw"] and "mango" not in row["raw"], f"keys row names Mango: {row['raw']}")

        if errors:
            print("\n".join(errors))
            sys.exit(1)
        print("umbriel session contract ok")
        PY
        touch "$out"
      '';
}
