{
  pkgs,
  home,
  nixos,
  appearance,
  ...
}:
let
  mango = home.wayland.windowManager.mango.settings;
  metadata = pkgs.writeText "unified-noctalia-session.json" (
    builtins.toJSON {
      targets = [
        "mango-session.target"
      ];
      graphicalSessionTargets = home.nixDotfiles.graphicalSessionTargets;
      noctalia = {
        wantedBy = map (unit: if pkgs.lib.hasSuffix ".target" unit then unit else "${unit}.target") (
          home.systemd.user.services.noctalia.Install.WantedBy or [ ]
        );
        execStart = home.systemd.user.services.noctalia.Service.ExecStart or "";
      };
      polkit = {
        wantedBy = map (unit: if pkgs.lib.hasSuffix ".target" unit then unit else "${unit}.target") (
          home.systemd.user.services.polkit-gnome-authentication-agent-1.Install.WantedBy or [ ]
        );
      };
      bridge = {
        wantedBy = map (unit: if pkgs.lib.hasSuffix ".target" unit then unit else "${unit}.target") (
          home.systemd.user.services.clipboard-bridge.Install.WantedBy or [ ]
        );
      };
      packageNames = map (pkg: (pkgs.lib.parseDrvName pkg.name).name) home.home.packages;
      binds = (mango.bind or [ ]) ++ (mango.key_mode.common.bindl or [ ]);
      configFiles = builtins.attrNames home.xdg.configFile;
      homeFiles = builtins.attrNames home.home.file;
      windowRules = mango.window_rule or [ ];
    }
  );
in
{
  mango-blur-sampling = import ./mango/blur-check.nix {
    inherit pkgs;
    mango = nixos.programs.mango.package;
  };

  # The Mango session owns the shell: Noctalia plus the polkit agent and the
  # X11 clipboard bridge are services on every session target, and no Mango
  # shell package (mangobar/mako/swayosd/fuzzel/swaylock/wallpaper daemons) is
  # installed any more. The generated Noctalia config, palette and Mango rule
  # table are read here so the visual contract is asserted, not just compared
  # as attribute names.
  unified-noctalia-session =
    pkgs.runCommand "unified-noctalia-session-check"
      {
        nativeBuildInputs = [ pkgs.python3 ];
        inherit metadata;
        PALETTE_FILE = home.xdg.configFile."noctalia/palettes/one-dark.json".source;
        NOCTALIA_CONFIG = home.xdg.configFile."noctalia/config.toml".source;
        MANGO_CONFIG = home.xdg.configFile."mango/config.conf".source;
        EXPECTED_ON_SURFACE = appearance.brightFg;
        EXPECTED_ON_SURFACE_VARIANT = appearance.fg;
        EXPECTED_BLUE = appearance.blue;
        EXPECTED_FG = appearance.fg;
        EXPECTED_BG = appearance.bg;
        EXPECTED_SURFACE = appearance.surface;
        # The local hideclients plugin: manifest and the generated Luau entry.
        PLUGIN_MANIFEST = home.home.file.".local/share/noctalia/plugins/hideclients/plugin.toml".source;
        PLUGIN_ENTRY = home.home.file.".local/share/noctalia/plugins/hideclients/indicator.luau".source;
        EXPECTED_MMSG = "${nixos.programs.mango.package}/bin/mmsg";
      }
      ''
        python3 - "$metadata" <<'PY'
        import json, os, re, sys, tomllib

        data = json.load(open(sys.argv[1], "r", encoding="utf-8"))
        targets = set(data["targets"])
        errors = []

        def want(cond, message):
            if not cond:
                errors.append(message)

        want(set(data["graphicalSessionTargets"]) >= targets, "graphicalSessionTargets misses a session target")
        for name in ("noctalia", "polkit", "bridge"):
            want(set(data[name]["wantedBy"]) >= targets, f"{name} is not wanted by all session targets")
        want("noctalia" in data["packageNames"], "noctalia package is not installed")
        forbidden = {
            "mangobar", "mako", "swayosd", "fuzzel", "swaylock",
            "sweetbgd", "matuwall", "cliphist", "cliphist-tui", "wl-clip-persist",
            "umbriel", "luciole",
        }
        leftovers = forbidden.intersection(data["packageNames"])
        want(not leftovers, f"removed shell packages are still installed: {sorted(leftovers)}")
        binds = "\n".join(data["binds"])
        for marker in (
            "noctalia msg panel-toggle launcher",
            "noctalia msg panel-toggle clipboard",
            "noctalia msg panel-toggle session",
            "noctalia msg session lock",
            "noctalia msg screenshot-fullscreen",
            "noctalia msg volume-up",
            "noctalia msg brightness-up",
            "noctalia msg media toggle",
            "noctalia msg media stop",
            "noctalia msg media previous",
            "noctalia msg media next",
        ):
            want(marker in binds, f"missing bind marker: {marker}")
        want("SUPER+SHIFT,Escape,spawn," in binds, "Mango session panel bind is missing")
        want("playerctl" not in binds, "Mango still spawns playerctl for media keys")
        for marker in ("fuzzel", "cliphist", "swayosd-client", "wallpaper-pick", "screenshot-screen", "session-lock"):
            want(marker not in binds, f"stale shell bind: {marker}")
        want("noctalia/config.toml" in data["configFiles"], "Noctalia config file missing")
        want(
            "Pictures/Wallpapers/managed" in data["homeFiles"],
            "managed wallpaper link farm is not installed",
        )

        # Palette role semantics: body text is brightFg, secondary is fg.
        with open(os.environ["PALETTE_FILE"], "r", encoding="utf-8") as fh:
            palette = json.load(fh)["dark"]
        want(
            palette["on_surface"] == os.environ["EXPECTED_ON_SURFACE"],
            "palette on_surface is not the body (brightFg) token",
        )
        want(
            palette["on_surface_variant"] == os.environ["EXPECTED_ON_SURFACE_VARIANT"],
            "palette on_surface_variant is not the secondary (fg) token",
        )
        want(
            palette["secondary"] == os.environ["EXPECTED_BLUE"],
            "focus rings and current-item markers must use the shared blue token",
        )

        # The shell primary is 60% blue + 40% fg (ratio 0.4 weights fg). Recompute
        # it here so a change to the mix cannot silently drift from docs/visual.md.
        def rgb(value):
            value = value.lstrip("#")
            return [int(value[index:index + 2], 16) for index in (0, 2, 4)]

        def mix(base, toward, ratio):
            return "#" + "".join(
                f"{int(round(b * (1.0 - ratio) + t * ratio)):02x}"
                for b, t in zip(rgb(base), rgb(toward))
            )

        def luminance(value):
            def channel(raw):
                raw /= 255.0
                return raw / 12.92 if raw <= 0.04045 else ((raw + 0.055) / 1.055) ** 2.4

            r, g, b = rgb(value)
            return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)

        def contrast(a, b):
            high, low = sorted((luminance(a), luminance(b)), reverse=True)
            return (high + 0.05) / (low + 0.05)

        expected_primary = mix(os.environ["EXPECTED_BLUE"], os.environ["EXPECTED_FG"], 0.4)
        want(
            palette["primary"] == expected_primary,
            f"shell primary {palette['primary']} is not the 60/40 blue+fg mix {expected_primary}",
        )
        want(
            contrast(palette["primary"], os.environ["EXPECTED_BG"]) >= 6.9,
            "shell primary lost its large-text contrast on the shell background",
        )
        want(
            contrast(palette["primary"], os.environ["EXPECTED_SURFACE"]) >= 6.0,
            "shell primary lost its large-text contrast on panel surfaces",
        )

        # Generated config: wallpaper browsing root, OSD corner, bar hierarchy.
        with open(os.environ["NOCTALIA_CONFIG"], "rb") as fh:
            config = tomllib.load(fh)
        want(
            config["wallpaper"]["directory"] == "~/Pictures/Wallpapers",
            "wallpaper panel directory is not the managed parent",
        )
        want(config["osd"]["position"] == "bottom_center", "OSD is not bottom_center")
        want(config["osd"]["offset_y"] == 48, "OSD offset_y is not 48")
        want(
            config["notification"].get("position", "top_right") == "top_right",
            "notification corner must stay top_right",
        )
        workspaces = config["widget"]["workspaces"]
        want(workspaces["occupied_color"] == "on_surface", "occupied workspaces must use on_surface")
        # Noctalia dims unoccupied tags on top of the role; stacking fg would
        # drop the empty numbers below the text contrast floor on the wallpaper.
        want(workspaces["empty_color"] == "on_surface", "empty workspaces must use on_surface")
        want(
            workspaces["focused_color"] == "#61afef",
            "focused workspace lost the One Dark blue marker",
        )
        # Noctalia v5 active_window min_length/max_length are pixel widths
        # (upstream 80/260), not character counts. The old 0/160 pair was
        # character-shaped and truncated titles to roughly a dozen glyphs.
        active_window = config["widget"]["active_window"]
        cap = active_window.get("max_length", 260)
        want(
            isinstance(cap, int) and cap >= 260,
            f"active_window max_length {cap!r} is narrower than the upstream 260 px pixel cap",
        )
        floor = active_window.get("min_length", 80)
        want(
            isinstance(floor, int) and 0 <= floor <= cap,
            f"active_window min_length {floor!r} is not a valid pixel floor",
        )
        want(
            config["notification"].get("show_progress_bar", True) is False,
            "notification progress bar replaces the neutral border with an accent line",
        )
        want(
            config["shell"]["launch_apps_as_systemd_services"] is True,
            "launcher apps must run as systemd user services so a shell restart does not kill them",
        )
        want("月" in config["widget"]["clock"]["format"], "bar clock lost its date")

        # Mango window rules: read the generated config (the parser's actual
        # input) and repeat the rule-table checks: 255-byte value limit, valid
        # regexes, then the Noctalia Settings resolution.
        with open(os.environ["MANGO_CONFIG"], "r", encoding="utf-8") as fh:
            rules = [
                line.split("=", 1)[1].strip()
                for line in fh
                if line.split("=", 1)[0].strip() == "window_rule"
            ]
        want(bool(rules), "Mango window rule table is empty")
        want(
            len(rules) == len(data["windowRules"]),
            "generated Mango config and settings disagree on the rule count",
        )
        rows = []
        for rule in rules:
            want(
                len(rule.encode()) <= 255,
                f"window rule exceeds the parser's 255-byte value limit: {rule}",
            )
            try:
                row = dict(field.strip().split(":", 1) for field in rule.split(","))
            except ValueError:
                want(False, f"window rule is not field:value list: {rule}")
                continue
            for key in ("app_id", "title"):
                if key in row:
                    try:
                        re.compile(row[key])
                    except re.error as exc:
                        want(False, f"invalid {key} regex in rule {rule}: {exc}")
            rows.append(row)

        def resolve(app, title):
            result = {}
            for row in rows:
                if all(
                    key not in row or re.search(row[key], value)
                    for key, value in (("app_id", app), ("title", title))
                ):
                    result.update(row)
            return result

        settings = resolve("dev.noctalia.Noctalia", "Noctalia Settings")
        want(settings.get("is_floating") == "1", "Noctalia Settings window is not floating")
        want(
            settings.get("width") == "1020" and settings.get("height") == "900",
            "Noctalia Settings window must float at 1020x900",
        )

        # Local Noctalia plugin restoring the mangobar-era minimized-client
        # counter: files installed, plugin enabled, widget placed on the bar,
        # and the Luau entry templated with a real mmsg path.
        for target in (
            ".local/share/noctalia/plugins/hideclients/plugin.toml",
            ".local/share/noctalia/plugins/hideclients/indicator.luau",
        ):
            want(target in data["homeFiles"], f"hideclients plugin file missing: {target}")
        want(
            "nix-dotfiles/hideclients" in config.get("plugins", {}).get("enabled", []),
            "hideclients plugin is not enabled in the generated config",
        )
        want(
            "hideclients" in config["bar"]["main"]["start"],
            "hideclients widget is not placed on the bar",
        )
        want(
            config["widget"]["hideclients"]["type"] == "nix-dotfiles/hideclients:indicator",
            "hideclients widget type is wrong",
        )
        with open(os.environ["PLUGIN_MANIFEST"], "rb") as fh:
            manifest = tomllib.load(fh)
        want(manifest.get("id") == "nix-dotfiles/hideclients", "plugin manifest id mismatch")
        want(manifest.get("plugin_api") == 3, "plugin manifest api level mismatch")
        want(
            any(entry.get("id") == "indicator" for entry in manifest.get("widget") or []),
            "plugin manifest has no indicator widget",
        )
        with open(os.environ["PLUGIN_ENTRY"], "r", encoding="utf-8") as fh:
            entry_text = fh.read()
        for placeholder in ("@mmsg@", "@mutedFg@"):
            want(placeholder not in entry_text, f"plugin entry keeps {placeholder}")
        want(
            os.environ["EXPECTED_MMSG"] in entry_text,
            "plugin entry has no absolute mmsg path",
        )

        if errors:
            print("\n".join(errors))
            sys.exit(1)
        print("unified Noctalia session contract ok")
        PY
        touch $out
      '';

  # `noctalia config validate` parses the generated TOML with the shell's own
  # schema at build time, so renamed, unknown or mistyped settings fail here
  # instead of being silently ignored at runtime. The offline validator cannot
  # load local plugins, so the unmatched hideclients widget-type warning is the
  # only accepted diagnostic; an empty warning set stays valid if a future
  # Noctalia release starts resolving local plugin manifests.
  noctalia-config-schema =
    let
      noctalia = pkgs.local.noctaliaDesktop.noctalia;
    in
    pkgs.runCommand "noctalia-config-schema-check"
      {
        nativeBuildInputs = [ noctalia ];
        CONFIG = home.xdg.configFile."noctalia/config.toml".source;
      }
      ''
        export HOME="$TMPDIR/home" XDG_RUNTIME_DIR="$TMPDIR/runtime"
        mkdir -p "$HOME" "$XDG_RUNTIME_DIR"
        report="$TMPDIR/report"
        if ! ${pkgs.lib.getExe noctalia} config validate "$CONFIG" > "$report" 2>&1; then
          cat "$report"
          exit 1
        fi
        cat "$report"
        grep -E '^(WARN|ERR|ERROR)' "$report" \
          | grep -vF 'widget.hideclients: unrecognized widget type' > "$TMPDIR/unexpected" || true
        if [ -s "$TMPDIR/unexpected" ]; then
          echo "unexpected Noctalia config diagnostics:"
          cat "$TMPDIR/unexpected"
          exit 1
        fi
        grep -qF 'Config is valid' "$report"
        touch "$out"
      '';

  # The plugin only runs inside a live Noctalia/Mango session, so this executes
  # the templated Luau entry against mocked host globals and covers the logic a
  # config assertion cannot: count aggregation, hiding at zero, the click gate,
  # and recovery when noctalia.runAsync refuses to start a poll.
  hideclients-plugin =
    pkgs.runCommand "hideclients-plugin-check"
      {
        nativeBuildInputs = [ pkgs.lua5_4 ];
        ENTRY = home.home.file.".local/share/noctalia/plugins/hideclients/indicator.luau".source;
      }
      ''
        for scenario in \
          hides_at_zero \
          count \
          click_gate \
          busy_recovery \
          poll_error \
          decode_failure \
          non_mango; do
          ${pkgs.lib.getExe pkgs.lua5_4} ${./mango/hideclients-check.lua} "$ENTRY" "$scenario"
        done
        touch "$out"
      '';
}
