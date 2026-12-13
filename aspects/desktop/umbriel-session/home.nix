{ palette }:
{
  hostFacts,
  lib,
  pkgs,
  ...
}:
let
  inherit (hostFacts) display;
  alpha = color: opacity: "${color}${opacity}";
  toml = pkgs.formats.toml { };
  # One Dark roles from the shared palette. Umbriel's own surfaces (panels,
  # overview, borders) follow the same contract as the shell.
  colors = {
    background = alpha palette.bg "FF";
    text_primary = alpha palette.brightFg "FF";
    text_muted = alpha palette.muted "FF";
    accent_primary = alpha palette.blue "FF";
    accent_secondary = alpha palette.purple "FF";
    warning = alpha palette.yellow "FF";
    error = alpha palette.red "FF";
    insert_hint = alpha palette.blue "80";
    backdrop = alpha palette.black "FF";
    shadow = alpha palette.black "66";
  };
  # The shared chord vocabulary: launch/terminal/files,
  # focus and movement, workspaces, layout, scratchpad and Noctalia panels.
  keybinds = {
    "Alt+Space" = "spawn noctalia msg panel-toggle launcher";
    "Super+Return" = {
      action = "spawn workspace-terminal";
      repeat = false;
    };
    "Super+E" = {
      action = "spawn workspace-files";
      repeat = false;
    };
    "Super+B" = {
      action = "spawn workspace-browser";
      repeat = false;
    };
    "Super+Alt+H" = {
      action = "spawn herdr-terminal";
      repeat = false;
    };
    "Super+Shift+Return" = {
      action = "spawn kitty --class=mayon-scratch";
      repeat = false;
    };
    "Super+Shift+E" = {
      action = "spawn kitty --class=mayon-files yazi";
      repeat = false;
    };
    "Ctrl+Shift+Escape" = {
      action = "spawn kitty --class=mayon-monitor btop";
      repeat = false;
    };
    "Super+Shift+C" = {
      action = "spawn kitty --class=mayon-clash clashtui-mayon";
      repeat = false;
    };
    "Super+Shift+D" = {
      action = "spawn kitty --class=mayon-tools mayon-tools";
      repeat = false;
    };
    "Super+Shift+B" = {
      action = "spawn kitty --class=mayon-bili bilitui";
      repeat = false;
    };
    "Super+F1" = {
      action = "cheatsheet-toggle";
      repeat = false;
    };
    "Super+Q" = {
      action = "window-close";
      repeat = false;
    };
    "Super+Shift+Escape" = "spawn noctalia msg panel-toggle session";
    "Super+Alt+L" = "spawn noctalia msg session lock";
    "Super+V" = "spawn noctalia msg panel-toggle clipboard";
    "Super+W" = "spawn noctalia msg panel-toggle wallpaper";
    "Super+0" = "overview-toggle";
    "Super+Tab" = "window-focus-last";
    "Super+U" = "workspace-next";
    "Super+I" = "workspace-previous";
    "Super+Alt+J" = "window-focus-next";
    "Super+Alt+K" = "window-focus-previous";
    "Super+C" = "column-center";
    "Super+Home" = "column-focus-first";
    "Super+End" = "column-focus-last";
    "Super+Shift+I" = "layout-master-count-increase";
    "Super+Shift+U" = "layout-master-count-decrease";
    "Super+Alt+R" = "spawn gsr-save-replay";
    "Super+Alt+Shift+R" = "config-reload";
    "Super+Alt+T" = "spawn mark-shot --ocr";
    "Super+Shift+P" = "dpms-off";
    "Super+Shift+O" = "dpms-on";

    "Super+Left" = "window-focus-left";
    "Super+J" = "window-focus-down";
    "Super+Down" = "window-focus-down";
    "Super+K" = "window-focus-up";
    "Super+Up" = "window-focus-up";
    "Super+L" = "window-focus-right";
    "Super+Right" = "window-focus-right";

    "Super+Shift+Left" = "column-move-left";
    "Super+Shift+J" = "window-move-down";
    "Super+Shift+Down" = "window-move-down";
    "Super+Shift+K" = "window-move-up";
    "Super+Shift+Up" = "window-move-up";
    "Super+Shift+L" = "column-move-right";
    "Super+Shift+Right" = "column-move-right";

    "Super+1" = "workspace-switch 1";
    "Super+2" = "workspace-switch 2";
    "Super+3" = "workspace-switch 3";
    "Super+4" = "workspace-switch 4";
    "Super+5" = "workspace-switch 5";
    "Super+6" = "workspace-switch 6";
    "Super+7" = "workspace-switch 7";
    "Super+8" = "workspace-switch 8";
    "Super+9" = "workspace-switch 9";
    "Super+Shift+1" = "window-move-to-workspace 1";
    "Super+Shift+2" = "window-move-to-workspace 2";
    "Super+Shift+3" = "window-move-to-workspace 3";
    "Super+Shift+4" = "window-move-to-workspace 4";
    "Super+Shift+5" = "window-move-to-workspace 5";
    "Super+Shift+6" = "window-move-to-workspace 6";
    "Super+Shift+7" = "window-move-to-workspace 7";
    "Super+Shift+8" = "window-move-to-workspace 8";
    "Super+Shift+9" = "window-move-to-workspace 9";

    "Super+Space" = {
      action = "window-toggle-floating";
      repeat = false;
    };
    "Super+F" = {
      action = "window-toggle-maximize";
      repeat = false;
    };
    "Super+Shift+F" = {
      action = "window-toggle-fullscreen";
      repeat = false;
    };
    "Super+M" = {
      action = "window-toggle-maximize-to-edges";
      repeat = false;
    };
    "Super+Comma" = "window-consume-left";
    "Super+Period" = "window-consume-right";
    "Super+R" = "workspace-set-layout toggle";
    "Super+Shift+R" = "window-cycle-primary-extent-back";
    "Super+Minus" = "window-modify-primary-extent -0.05";
    "Super+Equal" = "window-modify-primary-extent +0.05";
    "Super+Ctrl+Minus" = "window-modify-secondary-extent -0.05";
    "Super+Ctrl+Equal" = "window-modify-secondary-extent +0.05";

    "Super+Shift+Space" = {
      action = "window-move-to-scratchpad";
      repeat = false;
    };
    "Super+Ctrl+Tab" = "scratchpad-focus-next";
    "Super+Ctrl+Space" = {
      action = "window-restore-from-scratchpad";
      repeat = false;
    };
    "Super+H" = {
      action = "window-minimize";
      repeat = false;
    };
    "Super+Shift+H" = {
      action = "window-restore-from-scratchpad";
      repeat = false;
    };

    "Print" = "spawn mark-shot";
    "Ctrl+Print" = "spawn noctalia msg screenshot-fullscreen";
    "Shift+Print" = "spawn mark-shot --scroll";
    "Super+Print" = "spawn ocr-region";
    "Super+Shift+Print" = "spawn ocr-screen";
    # Mark Shot also owns recording, QR/barcode scanning and its settings
    # window; these bindings keep the Rikka-style capture family reachable.
    "Super+Alt+Print" = "spawn mark-shot --record";
    "Super+Ctrl+Print" = "spawn mark-shot --record-select";
    "Super+Alt+Q" = "spawn mark-shot --scan";
    "Super+Alt+S" = "spawn mark-shot --settings";
    "Super+Shift+N" = "spawn headset-mic toggle";
    "Super+Shift+XF86Assistant" = {
      release = "spawn ${lib.getExe pkgs.mayonVoice} toggle";
    };

    "XF86AudioRaiseVolume" = {
      action = "spawn noctalia msg volume-up";
      repeat = true;
    };
    "XF86AudioLowerVolume" = {
      action = "spawn noctalia msg volume-down";
      repeat = true;
    };
    "XF86AudioMute" = {
      action = "spawn noctalia msg volume-mute";
      repeat = false;
    };
    "XF86AudioMicMute" = {
      action = "spawn noctalia msg mic-mute";
      repeat = false;
    };
    "XF86MonBrightnessUp" = {
      action = "spawn noctalia msg brightness-up";
      repeat = true;
    };
    "XF86MonBrightnessDown" = {
      action = "spawn noctalia msg brightness-down";
      repeat = true;
    };
    "XF86AudioPlay" = {
      action = "spawn noctalia msg media toggle";
      repeat = false;
    };
    "XF86AudioStop" = {
      action = "spawn noctalia msg media stop";
      repeat = false;
    };
    "XF86AudioPrev" = {
      action = "spawn noctalia msg media previous";
      repeat = false;
    };
    "XF86AudioNext" = {
      action = "spawn noctalia msg media next";
      repeat = false;
    };
  };
  # Append-only export consumed by `mayon-tools keys`. The keyboard mode is
  # always the compositor's default mode; a release-only binding becomes
  # `bindr`, everything else `bind`.
  splitChord =
    chord:
    let
      parts = lib.splitString "+" chord;
      key = lib.last parts;
      modifiers =
        if builtins.length parts == 1 then "NONE" else lib.concatStringsSep "+" (lib.init parts);
    in
    {
      inherit key modifiers;
    };
  bindingRows = lib.concatLists (
    lib.mapAttrsToList (
      chord: value:
      let
        parts = splitChord chord;
        # The export row is `modifiers,key,action,args`; Umbriel stores the
        # action and its arguments as one string, so split on the first space.
        renderAction =
          action:
          let
            words = lib.splitString " " action;
          in
          if builtins.length words < 2 then
            action
          else
            "${builtins.head words},${lib.concatStringsSep " " (builtins.tail words)}";
        rows =
          if builtins.isAttrs value then
            lib.optional (value ? action) {
              kind = "bind";
              inherit (value) action;
            }
            ++ lib.optional (value ? release) {
              kind = "bindr";
              action = value.release;
            }
          else
            [
              {
                kind = "bind";
                action = value;
              }
            ];
      in
      map (row: {
        mode = "default";
        inherit (row) kind;
        raw = "${parts.modifiers},${parts.key},${renderAction row.action}";
      }) rows
    ) keybinds
  );
  # A display section keyed by the connector keeps the panel configuration
  # stable regardless of how the EDID identity is spelled by the compositor.
  settings = {
    general = {
      mod_key = "Super";
      xwayland = true;
      xwayland_native_resolution = true;
      xwayland_primary_output = display.name;
      show_cheatsheet = false;
    };
    output.${display.name} = {
      mode = "${toString display.width}x${toString display.height}@${toString (builtins.floor display.refresh)}";
      position = [
        0
        0
      ];
      inherit (display) scale;
      focus_at_startup = true;
      workspaces = 9;
      vrr = "disabled";
      hdr = "off";
    };
    layout = {
      mode = "scrolling";
      gap = 12;
      extent_presets = [
        0.5
        0.8
        1.0
      ];
    };
    appearance = {
      prefer_no_csd = true;
      border_width = 2;
      corner_radius = 18;
      drag_opacity = 0.75;
      opaque_fullscreen = true;
      blur = {
        enabled = true;
        passes = 2;
        radius = 7;
      };
      shadow = {
        enabled = true;
        softness = 24;
        offset_x = 0;
        offset_y = 8;
      };
    };
    colors = colors // {
      border = {
        focused = alpha palette.blue "FF";
        unfocused = alpha palette.border "FF";
        outer = alpha palette.deep "FF";
      };
      overview = {
        background_tint = alpha palette.black "30";
        workspace_background = alpha palette.black "44";
        badge = alpha palette.blue "FF";
      };
    };
    inherit keybinds;
    input = {
      keyboard = {
        layout = "us";
        numlock_toggle = true;
      };
      touchpad = {
        tap = true;
        natural_scroll = true;
        disable_while_typing = true;
      };
    };
    # Noctalia portals, shell and scratch tools are layer-shell/regular
    # clients; float the Luciole chooser like the other session rules do.
    window_rule = [
      {
        match.app_id = "^dev[.]noctalia[.]luciole-chooser$";
        default_floating = true;
      }
      {
        match.app_id = "^(polkit-gnome-authentication-agent-1|lxqt-policykit-agent|org[.]kde[.]polkit-kde-authentication-agent-1|pinentry.*)$";
        default_floating = true;
      }
      {
        match.app_id = "^(xdg-desktop-portal-(gtk|gnome)|org[.]gtk[.]GtkFileChooserDialog)$";
        default_floating = true;
      }
      {
        match.app_id = "^mayon-(scratch|files|monitor|clash|tools|bili|herdr)$";
        default_floating = true;
        default_floating_size = {
          width = 0.82;
          height = 0.72;
        };
      }
    ];
  };
in
{
  xdg.configFile = {
    "umbriel/config.toml".source = toml.generate "umbriel-config.toml" settings;
    "keys-mayon/bindings.json".text = builtins.toJSON {
      version = 1;
      bindings = bindingRows;
    };
  };
}
