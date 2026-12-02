{
  pkgs,
  home,
  nixos,
  appearance,
  ...
}:
let
  mango = home.wayland.windowManager.mango.settings;
  unit = name: home.systemd.user.services.${name} or { };
  serviceUnit =
    name:
    let
      value = unit name;
      unitSection = value.Unit or { };
      install = value.Install or { };
      service = value.Service or { };
    in
    {
      wantedBy = map (
        target: if pkgs.lib.hasSuffix ".target" target then target else "${target}.target"
      ) (install.WantedBy or [ ]);
      partOf = unitSection.PartOf or [ ];
      after = unitSection.After or [ ];
      restart = service.Restart or "";
      type = service.Type or "";
      execStart = service.ExecStart or "";
      execCondition = service.ExecCondition or "";
      restartTriggers = unitSection."X-Restart-Triggers" or [ ];
    };
  metadata = pkgs.writeText "unified-noctalia-session.json" (
    builtins.toJSON {
      targets = [
        "mango-session.target"
      ];
      graphicalSessionTargets = home.nixDotfiles.graphicalSessionTargets;
      units = builtins.listToAttrs (
        map
          (name: {
            inherit name;
            value = serviceUnit name;
          })
          [
            "noctalia"
            "polkit-gnome-authentication-agent-1"
            "clipboard-bridge"
            "desktop-benchmark"
          ]
      );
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
        EXPECTED_SLEEP = "${pkgs.coreutils}/bin/sleep";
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
        units = data["units"]
        # Every session companion is pulled in by the session target, but only
        # starts after the target: Mango imports WAYLAND_DISPLAY and
        # MANGO_INSTANCE_SIGNATURE into the user manager while starting the
        # target, so a service ordered before it would run without the session
        # environment. PartOf keeps them attached to the session lifetime.
        for name in ("noctalia", "polkit-gnome-authentication-agent-1", "clipboard-bridge", "desktop-benchmark"):
            want(name in units, f"session unit is missing: {name}")
            want(set(units[name]["wantedBy"]) >= targets, f"{name} is not wanted by all session targets")
            want(set(units[name]["after"]) >= targets, f"{name} must start after the session target")
            want(set(units[name]["partOf"]) >= targets, f"{name} must be stopped with the session target")
        # Noctalia is the shell itself: notify readiness, restart on failure, and
        # restart when the generated config/palette changes on a system switch.
        want(units["noctalia"]["type"] == "notify", "noctalia.service must keep Type=notify")
        want(units["noctalia"]["restart"] == "on-failure", "noctalia.service must restart on failure")
        want(
            len(units["noctalia"]["restartTriggers"])
            == len([name for name in data["configFiles"] if name.startswith("noctalia/")]),
            "noctalia.service must restart when every generated Noctalia file changes",
        )
        # The bridge only makes sense with a Wayland session; a condition keeps
        # a missing WAYLAND_DISPLAY from turning Restart into a restart loop.
        want(
            units["clipboard-bridge"]["restart"] == "on-failure",
            "clipboard-bridge must restart on failure instead of always",
        )
        want(
            "WAYLAND_DISPLAY" in units["clipboard-bridge"]["execCondition"],
            "clipboard-bridge must gate on the Wayland session environment",
        )
        want(
            "WAYLAND_DISPLAY" in units["polkit-gnome-authentication-agent-1"]["execCondition"],
            "polkit agent must gate on the Wayland session environment",
        )
        # The benchmark collector is a one-shot per login; it must not be a
        # long-lived unit that keeps a timer armed.
        want(units["desktop-benchmark"]["type"] == "exec", "desktop-benchmark must keep Type=exec")
        want(units["desktop-benchmark"]["restart"] == "", "desktop-benchmark must not restart")
        want(
            "desktop-benchmark" in data["packageNames"],
            "the desktop benchmark collector is not installed, so no idle baseline is collected",
        )
        want(
            any(
                isinstance(arg, str) and "desktop-benchmark" in arg
                for arg in units["desktop-benchmark"]["execStart"]
            ),
            "desktop-benchmark.service does not run the collector binary",
        )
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
        # on_primary is the text/icon color on primary fills (launcher selection
        # row, control-center tiles); the mix must keep the secondary-text floor
        # under it even though primary itself never carries body text.
        want(
            contrast(palette["on_primary"], palette["primary"]) >= 4.5,
            "on_primary text on primary fills is below the 4.5:1 secondary-text floor",
        )
        # The focused-workspace marker and shell focus rings use the shared blue
        # token directly, so it has to stay readable as a marker on the shell and
        # panel backgrounds (palette-contrast only covers blue on selection).
        for background in ("EXPECTED_BG", "EXPECTED_SURFACE"):
            want(
                contrast(os.environ["EXPECTED_BLUE"], os.environ[background]) >= 4.5,
                f"blue focus marker drops below 4.5:1 on {background.removeprefix('EXPECTED_').lower()}",
            )

        # Generated config: wallpaper browsing root, OSD corner, bar hierarchy.
        with open(os.environ["NOCTALIA_CONFIG"], "rb") as fh:
            config = tomllib.load(fh)
        # Runtime cost: only the two samplers whose values the bar actually draws
        # may run. A non-zero interval reads /proc and schedules a wakeup for the
        # whole session even when nothing displays the value; every "0" below is
        # an idle-path wakeup that has been removed deliberately.
        monitor = config["system"]["monitor"]
        for key, expected in (
            ("cpu_poll_seconds", 2.0),
            ("memory_poll_seconds", 2.0),
            ("gpu_poll_seconds", 0.0),
            ("network_poll_seconds", 0.0),
            ("disk_poll_seconds", 0.0),
        ):
            want(
                float(monitor[key]) == expected,
                f"system.monitor.{key} is {monitor[key]!r}, expected {expected!r}",
            )
        # Shell services that only cost background samplers, HTTP requests or
        # D-Bus agents this desktop does not use: disabled by value, not by
        # omission.
        shell = config["shell"]
        want(shell["offline_mode"] is True, "offline_mode must stay on: it removes all shell HTTP")
        want(shell["telemetry_enabled"] is False, "telemetry must stay off")
        want(shell["screen_time_enabled"] is False, "screen-time tracking must stay off")
        want(shell["clipboard_enabled"] is True, "clipboard history panel is configured on the bar")
        want(shell["clipboard_history_max_entries"] == 50, "clipboard history cap drifted")
        want(config["plugins"]["auto_update"] == "none", "plugin background updates must stay disabled")
        want(config["calendar"]["enabled"] is False, "calendar service must stay disabled")
        want(config["weather"]["enabled"] is False, "weather service must stay disabled")
        want(config["location"]["auto_locate"] is False, "geolocation must stay disabled")
        want(config["backdrop"].get("enabled", True) is False, "backdrop blur must stay disabled")
        want(config["dock"].get("enabled", True) is False, "dock must stay disabled")
        lockscreen = config["lockscreen"]
        want(lockscreen["enabled"] is True, "lockscreen must stay enabled")
        want(lockscreen["lock_before_suspend"] is True, "suspend must still lock")
        want(
            lockscreen["blur_intensity"] >= 0.7,
            "lockscreen blur is weaker than the glass batch contract",
        )
        want(
            lockscreen["tint_intensity"] >= 0.4,
            "lockscreen One Dark tint is too weak to keep the glass neutral",
        )
        for behavior in ("lock", "screen-off"):
            want(
                config["idle"]["behavior"][behavior]["enabled"] is False,
                f"timed idle {behavior} must stay disabled",
            )
        # Floating capsule batch: the bar surface is transparent and every
        # widget grouping is a readable surface_container capsule on the sharp
        # wallpaper. It publishes no blur region and has no shadow; panels use
        # Noctalia's readable `soft` translucency and notification/OSD cards
        # stay above the text contrast floor even over a white client.
        want(
            0.88 <= config["notification"]["background_opacity"] <= 0.92,
            "notification opacity left the readable frosted range 0.88-0.92",
        )
        want(
            0.88 <= config["osd"]["background_opacity"] <= 0.92,
            "OSD opacity left the readable frosted range 0.88-0.92",
        )
        want(
            config["bar"]["main"]["background_opacity"] == 0.0,
            "capsule bar must keep the full-width surface transparent",
        )
        want(
            config["bar"]["main"].get("capsule") is True,
            "bar must render widget capsules",
        )
        want(
            0.90 <= float(config["bar"]["main"].get("capsule_opacity", 0)) <= 0.98,
            "capsule opacity left the readable range 0.90-0.98",
        )
        want(
            float(config["bar"]["main"].get("capsule_radius", 0)) >= 6,
            "capsules need a pill radius",
        )
        want(
            config["bar"]["main"]["compositor_blur"] is False,
            "bar must not publish a compositor blur region",
        )
        want(config["bar"]["main"]["shadow"] is False, "bar must not cast a shadow")
        want(
            int(config["bar"]["main"].get("margin_edge", 0)) >= 4,
            "bar must float away from the screen edge",
        )
        want(
            int(config["bar"]["main"].get("margin_ends", 0)) >= 16,
            "floating bar needs end margins",
        )
        want(
            config["shell"]["corner_radius_scale"] >= 1.0,
            "corner_radius_scale was flattened below the shell design ratio",
        )
        want(
            config["shell"]["panel"]["transparency_mode"] == "soft",
            "floating panels must use the soft translucency readable without compositor blur",
        )
        want(
            config["shell"]["shadow"]["alpha"] >= 0.55,
            "shell shadow alpha was dulled below the layered-surface contract",
        )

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

        # Mango-side blur contract: only selected client windows blur; every
        # Noctalia layer surface (bar, panels, OSD, notifications) stays
        # sharp. The bar blur exception was removed after it produced a
        # visible blurred rectangle under the bar.
        with open(os.environ["MANGO_CONFIG"], "r", encoding="utf-8") as fh:
            mango_conf = {}
            layer_rules = []
            for line in fh:
                key, sep, value = line.partition("=")
                if not sep:
                    continue
                key = key.strip()
                value = value.strip()
                if key == "layer_rule":
                    layer_rules.append(value)
                else:
                    mango_conf[key] = value
        for key, expected in (
            ("blur", "1"),
            ("blur_layer", "1"),
            ("blur_optimized", "1"),
            ("blur_params_radius", "7"),
            ("blur_params_num_passes", "2"),
            ("layer_animations", "0"),
            ("layer_shadows", "0"),
        ):
            want(
                mango_conf.get(key) == expected,
                f"Mango {key} is {mango_conf.get(key)!r}, expected {expected!r} for the glass contract",
            )
        want(
            layer_rules == ["layer_name:.*,no_blur:1"],
            "every Noctalia layer surface must stay no_blur:1; the bar blur exception is removed",
        )

        # Local Noctalia plugin restoring the mangobar-era minimized-client
        # counter: files installed, plugin enabled, widget placed on the bar,
        # and the Luau entry templated with real absolute paths. The entry must
        # subscribe to Mango's monitor event stream instead of polling it: the
        # old 1 s `get all-monitors` query spawned a process 86,400 times a day
        # and its update timer woke the shell every second while idle.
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
        for placeholder in ("@mmsg@", "@sleep@", "@mutedFg@"):
            want(placeholder not in entry_text, f"plugin entry keeps {placeholder}")
        want(
            os.environ["EXPECTED_MMSG"] in entry_text,
            "plugin entry has no absolute mmsg path",
        )
        want(
            os.environ["EXPECTED_SLEEP"] in entry_text,
            "plugin entry has no absolute sleep path for the reconnect wrapper",
        )
        want("watch all-monitors" in entry_text, "plugin entry must subscribe to the monitor stream")
        want(
            "get all-monitors" not in entry_text,
            "plugin entry must not poll get all-monitors any more",
        )
        want(
            "setUpdateInterval(30000)" in entry_text,
            "plugin entry's watchdog timer must stay at the 30 s recovery interval",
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
  # config assertion cannot: the single event stream at load, count aggregation
  # and repaint gating, malformed snapshots, the click gate, the non-Mango
  # session, and recovery when noctalia.runStream refuses the watch.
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
          malformed \
          refused_stream \
          click_gate \
          non_mango; do
          ${pkgs.lib.getExe pkgs.lua5_4} ${./mango/hideclients-check.lua} "$ENTRY" "$scenario"
        done
        touch "$out"
      '';

  # The bridge runs as a session service, so the only build-time gate is that
  # writeShellApplication accepts it (shellcheck) plus the script's own
  # argument/environment paths. Exercise them against a private runtime dir and
  # assert the payload temp files are cleaned up on every no-op path.
  clipboard-bridge =
    let
      bridge = import ../noctalia-shell/clipboard-bridge.nix { inherit pkgs; };
    in
    pkgs.runCommand "clipboard-bridge-check"
      {
        BRIDGE = bridge;
      }
      ''
        export XDG_RUNTIME_DIR="$TMPDIR/runtime"
        mkdir -p "$XDG_RUNTIME_DIR"
        unset WAYLAND_DISPLAY DISPLAY

        if "$BRIDGE/bin/clipboard-bridge" bogus; then
          echo "unknown subcommand must fail"
          exit 1
        fi
        # No Wayland display: the unit's ExecCondition skips this path at
        # runtime, and the script itself must exit cleanly without a temp file.
        "$BRIDGE/bin/clipboard-bridge" bridge </dev/null
        # A one-shot sync with no selection owner is a no-op, not a failure.
        "$BRIDGE/bin/clipboard-bridge" from-wayland </dev/null
        "$BRIDGE/bin/clipboard-bridge" from-x11 </dev/null
        if compgen -G "$XDG_RUNTIME_DIR/clipboard-bridge/cb-*" >/dev/null; then
          echo "clipboard-bridge left payload temp files behind:"
          ls -l "$XDG_RUNTIME_DIR/clipboard-bridge"
          exit 1
        fi
        touch "$out"
      '';
}
