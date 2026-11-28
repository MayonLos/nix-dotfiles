{ palette }:
{
  pkgs,
  lib,
  config,
  ...
}:
let
  toml = pkgs.formats.toml { };
  json = pkgs.formats.json { };
  noctalia = pkgs.local.noctaliaDesktop.noctalia;
  wallpapers = import ../../appearance/appearance/resources/wallpaper/package.nix {
    inherit pkgs palette;
  };

  # The minimized-window counter plugin reads Mango IPC (`mmsg`). Resolve an
  # absolute store path instead of relying on the Noctalia service PATH: a
  # missing command would leave the widget permanently hidden. The attribute
  # is guarded so configs without the Mango Home Manager module still evaluate.
  mangoPackage = lib.attrByPath [ "wayland" "windowManager" "mango" "package" ] null config;
  mmsg = if mangoPackage != null then lib.getExe' mangoPackage "mmsg" else "mmsg";

  # Mix two palette tokens in sRGB. Shell-only Material roles are derived from
  # primary/secondary, so a desaturated shell accent has to be built from the
  # shared tokens rather than added as a new source color.
  mixHex =
    base: toward: ratio:
    let
      digits = {
        "0" = 0;
        "1" = 1;
        "2" = 2;
        "3" = 3;
        "4" = 4;
        "5" = 5;
        "6" = 6;
        "7" = 7;
        "8" = 8;
        "9" = 9;
        "a" = 10;
        "b" = 11;
        "c" = 12;
        "d" = 13;
        "e" = 14;
        "f" = 15;
      };
      hexChars = lib.stringToCharacters "0123456789abcdef";
      body = hex: builtins.substring 1 6 hex;
      value = pair: digits.${builtins.substring 0 1 pair} * 16 + digits.${builtins.substring 1 1 pair};
      byte = i: builtins.substring (2 * i) 2;
      blended =
        i:
        let
          from = value (byte i (body base));
          to = value (byte i (body toward));
        in
        builtins.floor (from * (1.0 - ratio) + to * ratio + 0.5);
      hex =
        n:
        builtins.elemAt hexChars (builtins.div n 16)
        + builtins.elemAt hexChars (n - builtins.div n 16 * 16);
    in
    "#" + hex (blended 0) + hex (blended 1) + hex (blended 2);

  # One Dark -> Noctalia palette format 2 (16 direct roles plus terminal ANSI).
  oneDark = {
    version = 2;
    base = "One Dark";
    dark = {
      # Noctalia derives large fills (launcher selection, control-center tiles,
      # sliders) from primary. One Dark blue as a full tile is exactly the
      # high-saturation block the visual contract avoids, so the shell uses a
      # 40% blue + 60% secondary-text mix: same hue, much lower chroma, and
      # still >=7:1 as text on the shell bg. The bar's focused workspace keeps
      # the true blue as a fixed hex marker.
      primary = mixHex palette.blue palette.fg 0.4;
      on_primary = palette.black;
      # Focus rings, current-item markers and the wallpaper panel selection use
      # secondary; keep them the shared focus blue instead of One Dark green.
      secondary = palette.blue;
      on_secondary = palette.black;
      tertiary = palette.cyan;
      on_tertiary = palette.black;
      error = palette.red;
      on_error = palette.black;
      surface = palette.bg;
      # Token semantics from visual.md: brightFg is body text, fg is secondary.
      # muted is auxiliary only and fails the contrast floor on cards, so it is
      # deliberately not mapped to either text role.
      on_surface = palette.brightFg;
      surface_container = palette.surface;
      on_surface_variant = palette.fg;
      outline_variant = palette.border;
      shadow = palette.black;
      hover = palette.selection;
      on_hover = palette.brightFg;
      terminal = {
        background = palette.bg;
        foreground = palette.fg;
        cursor = palette.blue;
        cursor_text = palette.black;
        selection_bg = palette.selection;
        selection_fg = palette.brightFg;
        normal = {
          inherit (palette)
            black
            red
            green
            yellow
            blue
            cyan
            ;
          magenta = palette.purple;
          white = palette.fg;
        };
        bright = {
          black = palette.muted;
          inherit (palette)
            red
            green
            blue
            cyan
            ;
          yellow = palette.orange;
          magenta = palette.purple;
          white = palette.brightFg;
        };
      };
    };
  };
in
{
  # One attribute set: statix rejects repeated `home.*` keys, and the managed
  # wallpaper link plus the local plugin files are all Home Manager outputs of
  # this feature.
  home = {
    packages = [ noctalia ];

    # The appearance factory's 18-image link farm is the managed wallpaper set.
    # This feature owns only that link; user images under .../Wallpapers/local/
    # stay untouched. Noctalia's wallpaper panel browses [wallpaper] directory
    # below, one level above both directories.
    file = {
      "Pictures/Wallpapers/managed".source = wallpapers.directory;

      # Local Noctalia plugin (the implicit "local" source under the XDG data
      # home) that restores the mangobar-era minimized-clients counter. The
      # manifest is static; the Luau entry gets the absolute `mmsg` path and
      # the palette's muted token substituted at build time. [plugins] and the
      # bar below enable and place it.
      ".local/share/noctalia/plugins/hideclients/plugin.toml".source = ./plugins/hideclients/plugin.toml;
      ".local/share/noctalia/plugins/hideclients/indicator.luau".source =
        pkgs.replaceVars ./plugins/hideclients/indicator.luau
          {
            inherit mmsg;
            mutedFg = palette.muted;
          };
    };
  };

  # Palettes live next to the config and are selected by name, matching the
  # upstream Home Manager module's layout.
  xdg.configFile."noctalia/palettes/one-dark.json".source = json.generate "one-dark.json" oneDark;

  xdg.configFile."noctalia/config.toml".source = toml.generate "noctalia-config.toml" {
    shell = {
      # Empty means "whatever GTK/fontconfig resolves", which keeps the
      # repository's Inter/Noto configuration authoritative.
      font_family = "";
      corner_radius_scale = 0.8;
      telemetry_enabled = false;
      screen_time_enabled = false;
      # Offline: all palette/weather/geolocation fetches are unnecessary here
      # and this removes the only recurring outbound HTTP from the shell.
      offline_mode = true;
      # Launch apps as `systemd-run --user` services in app.slice. Noctalia's
      # default is a plain child of noctalia.service, so every HM switch that
      # rewrites shell config restarts the shell and kills every app the user
      # opened from its launcher (observed with the DSH desktop: the switch
      # interrupted the agent session twice). A service keeps its own cgroup
      # and survives shell restarts.
      launch_apps_as_systemd_services = true;
      settings_show_advanced = true;
      clipboard_enabled = true;
      clipboard_history_max_entries = 50;
      animation = {
        enabled = !palette.reducedMotion;
        speed = 1.0;
      };
      # Floating panels get the repository's soft, bordered look; the control
      # center stays attached to the bar so it opens under the clicked icon.
      panel = {
        transparency_mode = "solid";
        borders = true;
        border_color = "outline_variant";
        border_width = 1.0;
        shadow = true;
        launcher_placement = "floating";
        clipboard_placement = "floating";
        control_center_placement = "floating";
        wallpaper_placement = "attached";
        session_placement = "attached";
        open_near_click_control_center = true;
      };
      shadow = {
        direction = "down";
        alpha = 0.5;
      };
      # Minimal launcher: search + results, no chrome the shell does not use.
      launcher = {
        layout = "simple";
        compact = true;
        show_icons = false;
        categories = false;
        show_navigation_labels = false;
        show_settings_button = false;
        show_session_button = false;
        show_app_origin_indicator = false;
        track_usage = true;
        sort_by_usage = true;
      };
      # The Mango session uses the repository's polkit-gnome agent; Noctalia's
      # own agent cannot register from this session cgroup.
      polkit_agent = false;
      time_format = "{:%H:%M}";
      date_format = "%m-%d";
    };

    # The only plugin is the repository's local hideclients widget; no git
    # sources are configured, so background updates are disabled outright.
    plugins = {
      auto_update = "none";
      enabled = [ "nix-dotfiles/hideclients" ];
    };

    theme = {
      mode = "dark";
      source = "custom";
      custom_palette = "one-dark";
      pure_black_dark = false;
      templates.enable_community_templates = false;
    };

    # Optional shell services that this desktop does not use. Disabling them
    # removes their background samplers and DBus agents.
    calendar.enabled = false;
    weather.enabled = false;
    location.auto_locate = false;

    control_center = {
      show_avatar_border = false;
      media.show_visualizer = false;
    };

    wallpaper = {
      enabled = true;
      fill_mode = "crop";
      transition = [ "fade" ];
      transition_duration = 600;
      # One level above `managed/` and `local/`; an empty value would fall back
      # to the XDG Pictures root and mix screenshots into the picker.
      directory = "~/Pictures/Wallpapers";
    };
    wallpaper.default.path = "${wallpapers.default}";

    backdrop.enabled = false;

    notification = {
      enable_daemon = true;
      colorize_icons = false;
      group_by_app = true;
      scale = 0.95;
      background_opacity = 0.97;
      border = true;
      border_color = "outline_variant";
      border_width = 1;
      # The countdown line is drawn in the accent color and would replace the
      # card's neutral 1px border with a saturated edge for its whole lifetime.
      show_progress_bar = false;
      offset_x = 16;
      offset_y = 8;
    };

    osd = {
      # Notifications default to the top-right corner; keep the OSD away from
      # them. bottom_center also matches the retired swayosd placement.
      position = "bottom_center";
      kinds.keyboard_layout = false;
      hide_delay_ms = 1400;
      scale = 0.95;
      background_opacity = 0.95;
      border = true;
      border_color = "outline_variant";
      border_width = 1;
      offset_x = 16;
      offset_y = 48;
    };

    lockscreen = {
      enabled = true;
      lock_before_suspend = true;
      grace_period_seconds = 0;
      blurred_desktop = true;
      transition = [ "fade" ];
      transition_duration = 450;
      tint_color = "surface";
      blur_intensity = 0.6;
      tint_intensity = 0.35;
    };

    # No timed idle lock or screen-off, matching the previous Mango policy:
    # lock only on Super+Alt+L and before suspend.
    idle.behavior = {
      lock = {
        enabled = false;
        timeout = 600;
        action = "lock";
      };
      screen-off = {
        enabled = false;
        timeout = 660;
        action = "screen_off";
      };
    };

    # Only CPU and memory are shown in the bar; the GPU/network/disk samplers
    # are disabled with 0 seconds instead of paying for their polling.
    system.monitor = {
      enabled = true;
      cpu_poll_seconds = 2.0;
      memory_poll_seconds = 2.0;
      gpu_poll_seconds = 0;
      network_poll_seconds = 3.0;
      disk_poll_seconds = 10.0;
    };

    dock.enabled = false;

    bar = {
      order = [ "main" ];
      main = {
        position = "top";
        layer = "top";
        thickness = 30;
        # Fully transparent like the Mango mangobar; the bar itself publishes a
        # wallpaper-blur region only where its layer rule applies.
        background_opacity = 0.0;
        compositor_blur = false;
        border_width = 0.0;
        shadow = false;
        radius = 0;
        margin_ends = 0;
        margin_edge = 0;
        padding = 14;
        widget_spacing = 8;
        font_scale = 0.94;
        font_weight = 500;
        reserve_space = true;
        capsule = false;
        show_tooltip = true;
        start = [
          "workspaces"
          "hideclients"
        ];
        center = [ "active_window" ];
        end = [
          "tray"
          "network"
          "battery"
          "cpu"
          "ram"
          "notifications"
          "control-center"
          "clock"
        ];
      };
    };

    widget = {
      workspaces = {
        style = "minimal";
        show_labels = true;
        label_source = "id";
        max_label_chars = 1;
        # A fixed hex keeps the current tag the same One Dark blue as GTK/Qt
        # focus lines; the palette primary is a desaturated fill tone.
        focused_color = "#61afef";
        # Occupied and empty are a text hierarchy, not surfaces: both use the
        # body role and Noctalia dims unoccupied tags on top of it. Mapping
        # empty to on_surface_variant (fg) would stack that dimming and render
        # the empty numbers at ~3.4:1 on the wallpaper, below the text floor.
        occupied_color = "on_surface";
        empty_color = "on_surface";
        urgent_color = "error";
        change_color_on_hover = true;
        hide_when_empty = false;
      };
      active_window = {
        display = "text_only";
        title_scroll = "none";
        min_length = 0;
        max_length = 160;
        show_empty_label = false;
      };
      clock = {
        # Date + time; Chinese month/day literals keep the format independent
        # of the session LC_TIME locale (weekday abbreviations would not).
        format = "{:%m月%d日 %H:%M}";
        tooltip_format = "{:%Y-%m-%d %A}";
      };
      cpu = {
        type = "sysmon";
        stat = "cpu_usage";
        custom_label = "CPU";
        visualization = "none";
        show_value = true;
        show_glyph = false;
        label_show_units = true;
      };
      ram = {
        type = "sysmon";
        stat = "ram_used";
        custom_label = "MEM";
        visualization = "none";
        show_value = true;
        show_glyph = false;
        label_show_units = true;
      };
      # Local plugin placement; the counter hides itself until a Mango window
      # is minimized.
      hideclients.type = "nix-dotfiles/hideclients:indicator";
    };
  };
}
