{ palette }:
{
  config,
  hostFacts,
  inputs,
  osConfig,
  lib,
  pkgs,
  ...
}:
let
  inherit (hostFacts) display;
  reducedMotion = palette.reducedMotion or false;
  color = value: "0x${lib.removePrefix "#" value}ff";
  alphaColor = value: alpha: "0x${lib.removePrefix "#" value}${alpha}";
  helpPath = "${config.xdg.dataHome}/mango/keybindings.txt";
  renderBind =
    row:
    if lib.hasInfix ",__MANGO_HELP__" row then
      lib.replaceStrings
        [ ",__MANGO_HELP__" ]
        [
          ",${lib.getExe pkgs.kitty} --title Mango-keybindings ${pkgs.less}/bin/less ${lib.escapeShellArg helpPath}"
        ]
        row
    else
      row;
  sharedSessionVariables = import ./session-environment.nix {
    inherit lib;
  } config.systemd.user.sessionVariables;
  inherit (import ./mango/keybinds.nix { inherit lib pkgs display; })
    defaultBinds
    releaseBinds
    commonBinds
    hardwareBinds
    resizeBinds
    gestures
    helpText
    ;
in
{
  imports = [ inputs.mango.hmModules.mango ];
  xdg.dataFile."mango/keybindings.txt".text = helpText;

  # Append-only export of the final merged settings, including future key modes.
  # Keep raw rows (and their store dependencies) exactly as Mango receives them.
  xdg.configFile."keys-mayon/bindings.json".text = builtins.toJSON {
    version = 1;
    bindings =
      let
        settings = config.wayland.windowManager.mango.settings;
        rows =
          mode: values:
          lib.concatMap (kind: map (raw: { inherit mode kind raw; }) (lib.toList values.${kind})) (
            lib.filter (kind: builtins.match "(bind[a-z]*|mousebind[a-z]*|gesturebind[a-z]*)" kind != null) (
              builtins.attrNames values
            )
          );
      in
      rows "default" settings
      ++ lib.concatMap (mode: rows mode settings.key_mode.${mode}) (
        builtins.attrNames (settings.key_mode or { })
      );
  };

  # A system switch rewrites ~/.config/mango/config.conf behind the running
  # compositor, which keeps the old bindings until reload_config is dispatched.
  # Discover the live Mango socket directly (Home Manager activation runs as a
  # system service without the user manager's session environment) and reload
  # so new shortcuts work immediately after `nixos-rebuild switch`.
  home.activation.reloadMangoConfig = lib.hm.dag.entryAfter [ "writeBoundary" ] ''
    socket="$(ls -t "''${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"/mango-*.sock 2>/dev/null | head -n 1 || true)"
    if [ -n "$socket" ]; then
      # A failed reload is not fatal (the old keymap keeps working and the next
      # login picks the new config), but it must not be silent: report it in the
      # Home Manager activation log instead of swallowing the exit code.
      if ! MANGO_INSTANCE_SIGNATURE="$socket" ${lib.getExe' config.wayland.windowManager.mango.package "mmsg"} dispatch reload_config >/dev/null 2>&1; then
        echo "warning: could not reload the running Mango config from $socket; reload manually if the new keybinds are missing" >&2
      fi
    fi
  '';

  wayland.windowManager.mango = {
    enable = true;

    # Mango's systemd hook imports dynamic session variables and starts
    # mango-session.target. The static whitelist below is available to Mango's
    # early target request and to its HM autostart synchronization.
    systemd.enable = true;
    # Match the display-manager entry and its early dynamic environment import.
    package = osConfig.programs.mango.package;
    systemd.variables = lib.mkOptionDefault [ "XDG_SESSION_ID" ];

    settings = {
      monitor_rule = [
        "name:^${display.name}$,width:${toString display.width},height:${toString display.height},refresh:${toString display.refresh},x:0,y:0,scale:${toString display.scale},vrr:0"
      ];

      # Let X11 clients render at real pixels instead of being upscaled.
      #
      # Measured on 2026-09-18 with the default (0): `xdpyinfo` reported the X
      # screen as **1707x1067**, i.e. 2560/1.5 -- Xwayland runs at the LOGICAL
      # size and mango stretches every X surface 1.5x to fill the panel. That
      # is a bitmap upscale, so every X11 client is soft no matter what it
      # does internally; Steam's UI was the complaint that surfaced it, and the
      # NIXOS_OZONE_WL comment below is the same problem seen from the other
      # side.
      #
      # With 1, src/manage/client.c:xwayland_client_scale returns the monitor
      # scale, so mango sizes each X window in *physical* pixels and presents
      # it 1:1 ("windows display exactly 1:1", its own comment) -- nothing is
      # resampled. Measured with an xclock after flipping it:
      #
      #   compositor logical geometry   936 x 1010
      #   X-side geometry              1392 x 1503     ratio 1.487
      #
      # i.e. the client now renders into a buffer 1.5x its logical size. The
      # root X screen still *reports* 1707x1067; only per-window geometry
      # changes, which is enough.
      #
      # X clients then look small unless they scale themselves -- which is
      # exactly what `Xft.dpi: 144` in xresources.nix is for, and it is
      # already merged into this server (`xrdb -query` returns it). The two
      # settings are a pair; neither works alone.
      xwayland_ignore_scale = if display.scale > 1 then 1 else 0;

      # mango is exec'd straight from the session desktop file, not through a
      # login shell, so it inherits none of Home Manager's session variables --
      # niri got them because niri-session is a shell wrapper that sources
      # hm-session-vars.sh. Selected static session variables are copied from
      # systemd.user.sessionVariables so Mango and its children see the same
      # safe shared values. `env=` is setenv'd into the compositor's own
      # process at startup (src/main.c), not into child shells.
      #
      # The one that bites hardest is NIXOS_OZONE_WL: the nixpkgs Electron
      # wrappers add `--ozone-platform=wayland` only when it is set, so without
      # it every Electron app lands on XWayland and renders visibly blurry at
      # this 1.5x scale. The shared session variable declaration remains the
      # source of truth.
      #
      # Values needing shell expansion are dropped: mango expands `~/` and
      # nothing else, so a `${...}` or `$(...)` would be set as that literal
      # string. TMUX_TMPDIR is the one that hits this today; shells still get
      # it from hm-session-vars.sh, which is where it matters. Mango also caps
      # values at 255 bytes (including the generated leading space); long
      # values such as FZF_DEFAULT_OPTS stay in the
      # shell environment rather than making the compositor config invalid.
      env = lib.mapAttrsToList (n: v: "${n},${v}") (
        lib.filterAttrs (n: v: builtins.stringLength " ${n},${v}" <= 255) sharedSessionVariables
      );

      # Carried over from niri's `cursor` block. cursor_hide_on_keypress is
      # mango's spelling of niri's `hide-when-typing`; there is no global
      # prefer-no-csd equivalent (mango's allow_csd is a window_rule field only,
      # and it does not ask clients for decorations anyway).
      cursor_theme = palette.cursor.name;
      cursor_size = palette.cursor.size;
      cursor_hide_on_keypress = 1;
      # Keep pointer discovery and activation semantics; typing still hides it.
      cursor_hide_timeout = 0;
      focus_on_activate = 0;
      warp_cursor = 1;

      # Blur is only for selected translucent client windows (kitty and the
      # terminal/scratchpad family). Noctalia layer surfaces stay sharp: the
      # earlier bar layer blur produced an abrupt blurred rectangle under the
      # bar, so Noctalia now requests no compositor blur and Mango keeps every
      # layer surface at no_blur:1.
      blur = 1;
      blur_layer = 1;
      blur_optimized = 1;
      # Radius is nearly free in the dual-Kawase shader (same tap count); the
      # pass count is the cost multiplier on this Intel iGPU. 7/2 smooths the
      # translucent kitty windows without adding a third blur level.
      blur_params_radius = 7;
      blur_params_num_passes = 2;
      # Noctalia animates and shadows its own surfaces (upstream's Mango guide
      # asks for the same split). A compositor-side layer animation would add
      # a second transition, and Mango layer shadows are a rectangle that both
      # ignores Noctalia's per-panel radius and leaves an opaque fringe once a
      # layer blur is enabled, so both stay off.
      layer_animations = 0;
      shadows = 1;
      layer_shadows = 0;
      # Tiled windows use the border. Floating windows get a soft drop so
      # dialogs lift off the tiled surface.
      shadow_only_floating = 1;
      shadows_size = 20;
      shadows_blur = 34;
      shadows_position_x = 0;
      shadows_position_y = 11;
      shadows_color = alphaColor palette.black "66";

      # Inactive clients dim in place. Opacity stays 1. Fullscreen is exempt
      # upstream; this Mango has no per-window no_dim rule.
      dim_enable = 1;
      dim_focused_color = alphaColor palette.black "00";
      dim_unfocused_color = alphaColor palette.black "20";

      # Include the fallback canvas and drag/split hints in the same palette.
      root_color = color palette.bg;
      drop_color = "0x${lib.removePrefix "#" palette.blue}80";
      split_color = color palette.cyan;
      # 2 logical px is 3 device px at scale 1.5, so the focus stroke reads.
      # Unfocused uses the border token; focus stays blue.
      border_px = 2;
      border_color = "${color palette.border}";
      focus_color = "${color palette.blue}";
      urgent_color = "${color palette.red}";
      scratchpad_color = "${color palette.blue}";
      global_color = "${color palette.blue}";
      overlay_color = "${color palette.blue}";
      maximized_screen_color = "${color palette.blue}";
      # Keep one 18px outer radius on every client, not only when several
      # windows share the output. The capsule bar sits in the same visual
      # family, so window chrome is a touch rounder and airier than the
      # previous 16px/10-16px frame.
      border_radius = 18;
      gap_inner_horizontal = 12;
      gap_inner_vertical = 12;
      gap_outer_horizontal = 18;
      gap_outer_vertical = 18;
      # Keep the same gap, 2px border and 16px radius with a single tiled
      # window. The old "a lone tiled window fills the usable area" set
      # (smart_gaps plus no_border/no_radius_when_single) made one window look
      # fullscreen and then jump to a 10/16px gap, 2px border and 16px radius
      # as soon as a second client appeared. no_radius_when_single also
      # squared floating clients whenever the only tiled client was that lone
      # window, so removing all three options is what keeps floating windows
      # consistently framed. Monocle remains an intentional full-screen
      # stack; its own no-border/no-gap/no-radius options are separate and
      # stay on.
      smart_gaps = 0;
      no_border_when_single = 0;
      no_radius_when_single = 0;
      monocle_no_border = 1;
      monocle_no_gap = 1;
      monocle_no_radius = 1;

      animations = if reducedMotion then 0 else 1;
      # Open and close share one zoom. Tag changes slide a full output width
      # on their own path (tag_animation_direction), not this type.
      animation_type_open = "zoom";
      animation_type_close = "zoom";
      animation_fade_in = 1;
      animation_fade_out = 1;
      # Close opacity starts at this value and eases to 0. 1 keeps the first
      # frame solid. Open eases from this value up to the client opacity.
      fade_in_begin_opacity = 0;
      fade_out_begin_opacity = 1;
      # 0.92 is visible on a 165 Hz panel. The upstream 0.4 reads as a pop,
      # and 0.985 does not read as motion.
      zoom_initial_ratio = 0.92;
      zoom_end_ratio = 0.92;
      animation_duration_move = 180;
      animation_duration_open = 220;
      animation_duration_tag = 280;
      animation_duration_close = 180;
      # Focus duration interpolates border and dim, not a layout move.
      # Both client opacities stay 1, so this does not fade the window.
      animation_duration_focus = 120;
      # One ease-out curve. No overshoot. reducedMotion disables the set.
      animation_curve_open = "0.16,1.0,0.3,1.0";
      animation_curve_move = "0.16,1.0,0.3,1.0";
      animation_curve_tag = "0.16,1.0,0.3,1.0";
      animation_curve_close = "0.16,1.0,0.3,1.0";
      animation_curve_focus = "0.16,1.0,0.3,1.0";
      animation_curve_opacity_fade_in = "0.16,1.0,0.3,1.0";
      animation_curve_opacity_fade_out = "0.16,1.0,0.3,1.0";
      tag_animation_direction = 1;

      scroller_structs = 20;
      scroller_default_proportion = 0.9;
      scroller_focus_center = 0;
      scroller_prefer_center = 0;
      scroller_prefer_overspread = 1;
      edge_scroller_pointer_focus = 1;
      edge_scroller_focus_allow_speed = 0.0;
      scroller_proportion_preset = "0.5,0.8,1.0";
      scroller_ignore_proportion_single = 1;
      scroller_default_proportion_single = 1.0;

      # Avoid accidental tag changes at the screen edge while a game or video
      # is fullscreen, and keep the display awake during fullscreen playback.
      hotarea_disable_on_fullscreen = 1;
      idle_inhibit_when_fullscreen = 1;

      new_is_master = 1;
      # Every tag starts like tag 1: tile with a 60% master area. Layouts can
      # still be changed per tag at runtime.
      default_master_factor = 0.60;
      default_master_count = 1;
      tag_num = 9;
      tag_rule = [
        "id:*,layout_name:tile"
      ];
      # A larger centered preview makes titles/content readable on 1.5x DPI.
      overcircle_center_ratio = 0.68;
      jump_labels = "HJKLASDFGQWERTYUIOPZXCVBNM";
      # Preserve numbered tag navigation without wrapping at either end.
      tag_carousel = 0;
      overview_gap_inner = 12;
      overview_gap_outer = 24;
      scratchpad_width_ratio = 0.78;
      scratchpad_height_ratio = 0.78;
      single_scratchpad = 1;
      scratchpad_cross_monitor = 1;
      special_dim = 0.32;
      special_gap_inner_horizontal = 8;
      special_gap_inner_vertical = 8;
      special_gap_outer_horizontal = 20;
      special_gap_outer_vertical = 20;
      # switch_layout walks only this list. The three names are layouts[]
      # entries in the pinned arrange.c: tile, scroller, monocle.
      circle_layout = "tile,scroller,monocle";

      # Tabbed monocle exposes the full-screen stack as clickable tabs;
      # deck_tab_mode stays at its default because deck is outside circle_layout.
      monocle_tab_mode = 1;
      tab_bar_height = 32;
      tab_bar_decorate_font_desc = "${palette.fonts.mono} 10.5";
      tab_bar_decorate_fg_color = "${color palette.fg}";
      tab_bar_decorate_bg_color = "${color palette.deep}";
      tab_bar_decorate_focus_fg_color = "${color palette.blue}";
      tab_bar_decorate_focus_bg_color = "${color palette.selection}";
      tab_bar_decorate_border_color = "${color palette.border}";
      tab_bar_decorate_border_width = 1;
      tab_bar_decorate_corner_radius = 8;
      tab_bar_decorate_padding_x = 8;
      tab_bar_decorate_padding_y = 4;
      group_bar_height = 32;
      group_bar_close_button_enable = 0;
      group_bar_button_size = 16;
      group_bar_button_margin = 8;
      group_bar_button_color = color palette.red;
      group_bar_decorate_font_desc = "${palette.fonts.mono} 10.5";
      group_bar_decorate_fg_color = "${color palette.fg}";
      group_bar_decorate_bg_color = "${color palette.deep}";
      group_bar_decorate_focus_fg_color = "${color palette.blue}";
      group_bar_decorate_focus_bg_color = "${color palette.selection}";
      group_bar_decorate_border_color = "${color palette.border}";
      group_bar_decorate_border_width = 1;
      group_bar_decorate_corner_radius = 8;
      group_bar_decorate_padding_x = 8;
      group_bar_decorate_padding_y = 4;
      jump_label_decorate_font_desc = "${palette.fonts.mono} Bold 12";
      jump_label_decorate_fg_color = "${color palette.brightFg}";
      jump_label_decorate_bg_color = "${color palette.deep}";
      jump_label_decorate_focus_fg_color = "${color palette.blue}";
      jump_label_decorate_focus_bg_color = "${color palette.selection}";
      jump_label_decorate_border_color = "${color palette.border}";
      jump_label_decorate_border_width = 1;
      jump_label_decorate_corner_radius = 8;
      jump_label_decorate_padding_x = 8;
      jump_label_decorate_padding_y = 4;

      # overcircle/switcher titles otherwise inherit upstream green/Gruvbox.
      # Use the same type, outline and focused blue as the monocle tab bar.
      title_message_bar_height = 48;
      title_message_bar_gap = 12;
      title_message_bar_decorate_font_desc = "${palette.fonts.mono} 10.5";
      title_message_bar_decorate_fg_color = color palette.fg;
      title_message_bar_decorate_bg_color = color palette.deep;
      title_message_bar_decorate_focus_fg_color = color palette.blue;
      title_message_bar_decorate_focus_bg_color = color palette.selection;
      title_message_bar_decorate_border_color = color palette.border;
      title_message_bar_decorate_border_width = 1;
      title_message_bar_decorate_corner_radius = 8;
      title_message_bar_decorate_padding_x = 8;
      title_message_bar_decorate_padding_y = 4;

      repeat_rate = 30;
      repeat_delay = 400;
      numlock_on = 1;
      xkb_rules_layout = "us";
      tap_to_click = 1;
      trackpad_natural_scrolling = 1;
      trackpad_disable_while_typing = 1;
      trackpad_scroll_method = 1;
      trackpad_click_method = 1;
      trackpad_middle_button_emulation = 1;
      trackpad_accel_profile = 2;
      button_map = 0;
      sloppy_focus = 1;

      # 4 selects the nearest corner from the press point. 0 leaves the
      # pointer where it is. Pinned defaults are the southeast corner and a
      # warp (pointer.c treats 0 as "do not warp", not as "no corner").
      drag_corner = 4;
      drag_warp_cursor = 0;
      # An 8px grab strip is easier than the 1px outline without consuming
      # the default 10px of application edge controls. Super+R stays available.
      enable_border_resize = 1;
      border_resize_size = 8;
      drag_tile_to_tile = 1;
      enable_floating_snap = 1;
      snap_distance = 16;

      # Noctalia owns every layer surface (bar, panels, OSD, notifications,
      # lock) and none of them is blurred. Allowing the optimized wallpaper
      # cache behind the bar produced a visible blurred rectangle with a hard
      # edge under it (user feedback 2026-12-02); the bar is now a crisp
      # floating island with its own opaque-enough fill and outline, so the
      # compositor must not add a blur region for any layer surface.
      layer_rule = [
        "layer_name:.*,no_blur:1"
      ];

      # Single rule owner. Keep app destinations opt-in to preserve current tags.
      window_rule = import ./mango/window-rules.nix { inherit lib; };
      # Pinned Mango 0.19.7 supports 0/1/2; 2 gates tearing to fullscreen.
      # The rule table opts normal clients out and games in.
      allow_tearing = 2;

      # Launches, session controls, tag navigation, and dwm-style master-stack
      # operations.
      bind = map renderBind defaultBinds;
      bindr = map renderBind releaseBinds;

      # Default-mode gestures. none is a real modifier token and sets no
      # bits. Four-finger left/right switch occupied tags; both vertical
      # swipes toggle overview. Three-finger swipes are focusdir.
      gesturebind = gestures;

      # Binds that stay live in EVERY key_mode. Three facts forced this block
      # into existence, all read off the pinned 0.19.7 source:
      #
      #   1. A bind fires only when its mode matches. The mode test in
      #      src/input/keyboard.c (`keyboard_check_keybinding`) accepts
      #      `iscommonmode || (isdefaultmode && currently-default) ||
      #      mode-name-equal`, so the moment a non-default mode is entered,
      #      every bind above goes dead. src/input/pointer.c and
      #      src/input/trackpad.c apply the same test to mouse and gesture
      #      binds.
      #   2. `reload_config` does NOT reset the mode. `server.key_mode` is
      #      written only by set_key_mode() (src/dispatch/bind.c:978) and read
      #      by the input handlers and IPC -- the reload path never touches it.
      #      Reloading from inside a mode keeps you in that mode, so a config
      #      edit that drops or renames the mode would leave `common` as the
      #      only reachable layer.
      #   3. A bare key must not go here. `common` applies globally, so a
      #      `NONE,Escape` row would swallow Escape for every application --
      #      unusable in a terminal or editor. The common `bind` rows carry a
      #      modifier for that reason. Hardware `bindl` rows use `NONE`
      #      because those keys have none; bare Escape stays in resize only.
      #
      # These are MOVED, not copied, out of the top-level lists above.
      # check_key_binding_conflicts (src/config/conflict_check.c:141) calls a
      # chord conflicting when either side is `common` (`any_common`), and the
      # same test covers mousebind and bindl. A copy left in `default` warns at
      # parse time unless both rows are `bindc`. Home Manager writes
      # `key_mode = common` and then these bind / bindl / mousebind lines.
      key_mode = {
        common = {
          bind = commonBinds;

          # Same chords as the old top-level mousebind. Not repeated in default.
          mousebind = [
            "SUPER,btn_left,moveresize,curmove"
            "SUPER,btn_right,moveresize,curresize"
          ];

          # Hardware keys stay available in every key_mode, including while locked.
          # Bare Escape stays out of common; only resize mode binds it.
          bindl = hardwareBinds;

        };

        resize.bind = resizeBinds;
      };

    };

    # Mango has no column consume/expel, first/last-column movement,
    # preset column/window heights, center-visible-columns, floating/tiling
    # focus switching, or compositor screenshot dispatcher. Shortcut
    # inhibition is supported: allow_shortcuts_inhibit defaults to on.
    # Those missing actions are intentionally not recreated with unrelated
    # commands.

    # Keep this non-empty for Mango HM's environment/target synchronization
    # hook. Mango's C startup path also requests mango-session.target before
    # exec_once, so target startup does not depend on this hook winning a race.
    # Desktop shell services are owned by their own systemd user units; the
    # shared noctalia.service starts from mango-session.target.
    autostart_sh = ":";
    extraConfig = "";
  };
}
