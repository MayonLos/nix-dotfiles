{ palette }:
{ lib, pkgs, ... }:
let
  # Swayimg 5 replaced the INI configuration with a Lua init.lua script. The
  # viewer keeps its palette-derived look, while external actions become Lua
  # callbacks: upstream no longer substitutes a path into an `exec` action, so
  # the old `%q` patch cannot exist in 5.7 and paths must be shell-quoted here.
  #
  # Home Manager owns the init.lua target and the package through
  # programs.swayimg. Without a selected appearance the module stays enabled
  # but no managed config is written, matching the previous INI fallback.
  #
  # Formats decoded by the 26.11 swayimg build. Keep explicit MIME types:
  # image/* is not a wildcard in mimeapps.list.
  imageTypes = [
    "image/avif"
    "image/bmp"
    "image/gif"
    "image/heic"
    "image/heif"
    "image/jpeg"
    "image/jpg"
    "image/jxl"
    "image/pbm"
    "image/pjpeg"
    "image/png"
    "image/svg+xml"
    "image/tiff"
    "image/webp"
    "image/x-bmp"
    "image/x-exr"
    "image/x-png"
    "image/x-portable-anymap"
    "image/x-portable-bitmap"
    "image/x-portable-graymap"
    "image/x-portable-pixmap"
    "image/x-targa"
    "image/x-tga"
  ];

  argb = value: "0xff${lib.removePrefix "#" value}";

  luaConfig = ''
    -- Generated from user.appearance by aspects/apps/media/images.nix.
    -- Swayimg runs this after its built-in defaults; on_key replaces a chord
    -- that the defaults already bind, so Delete/f below win over upstream.
    local QUOTE = string.char(39)
    local BACKSLASH = string.char(92)

    local function shell_quote(value)
      -- Wrap one POSIX shell word in single quotes and expand embedded single
      -- quotes as a quote-backslash-quote sequence so no character is special.
      local escaped = value:gsub(QUOTE, QUOTE .. BACKSLASH .. QUOTE .. QUOTE)
      return QUOTE .. escaped .. QUOTE
    end

    local function run_helper(helper)
      local image = swayimg.viewer.get_image()
      if image then
        os.execute(helper .. " " .. shell_quote(image.path))
      end
    end

    local function step_image(dx, dy)
      local wnd = swayimg.get_window_size()
      local pos = swayimg.viewer.get_position()
      swayimg.viewer.set_abs_position(
        pos.x + math.floor(wnd.width * dx / 10),
        pos.y + math.floor(wnd.height * dy / 10))
    end

    local function switch_frame(delta)
      local image = swayimg.viewer.get_image()
      if image and image.frames > 1 then
        swayimg.viewer.frame = (swayimg.viewer.frame + delta) % image.frames
      end
    end

    swayimg.overlay = false
    -- Swayimg 4 defaulted to no window decoration on every compositor; 5.7
    -- keeps that default only for Sway, so request it explicitly elsewhere.
    swayimg.decoration = false
    swayimg.set_window_size(1280, 800)

    swayimg.imagelist.order = "numeric"
    swayimg.imagelist.recursive = false
    swayimg.imagelist.adjacent = true
    swayimg.imagelist.fsmon = true

    swayimg.text.visible = false
    -- A zero timeout disarms the hide timer, so toggled information stays.
    swayimg.text.timeout = 0
    swayimg.text.font = "${palette.fonts.sans}"
    -- 4.7's font.size was points; 11 pt at 96 dpi is about 15 logical pixels.
    swayimg.text.size = 15
    swayimg.text.color = ${argb palette.brightFg}
    swayimg.text.background = ${argb palette.deep}

    swayimg.viewer.default_scale = "optimal"
    swayimg.viewer.set_window_background(${argb palette.bg})
    -- The 4.7 grid default: 10px cells in the upstream grid colors.
    swayimg.viewer.set_image_chessboard(10, 0xff333333, 0xff4c4c4c)
    swayimg.viewer.text = {
      topleft = {},
      topright = {},
      bottomleft = { "{name}", "{frame.width}x{frame.height}", "Scale: {scale}" },
      bottomright = { "{list.index}" },
    }

    swayimg.gallery.thumb_size = 128
    swayimg.gallery.padding_size = 12
    swayimg.gallery.aspect = "fit"
    swayimg.gallery.window_color = ${argb palette.bg}
    swayimg.gallery.unselected_color = ${argb palette.surface}
    swayimg.gallery.selected_color = ${argb palette.selection}
    swayimg.gallery.border_color = ${argb palette.blue}
    swayimg.gallery.border_size = 1

    local function zoom(delta)
      local mouse = swayimg.get_mouse_pos()
      local scale = swayimg.viewer.scale
      swayimg.viewer.set_abs_scale(scale - scale * delta / 10.0, mouse.x,
                                   mouse.y)
    end

    -- Replacing on_scroll drops the upstream handler, so reimplement the
    -- modifier cases the old INI kept: plain and Ctrl wheel zoom around the
    -- pointer, Shift wheel switches image, Alt wheel switches frame. Plain
    -- horizontal scroll keeps the upstream pan step.
    swayimg.viewer.on_scroll(function(kmods, horizontal, vertical)
      if kmods == "Shift" and vertical ~= 0 then
        swayimg.viewer.open(vertical > 0 and "next" or "prev")
      elseif kmods == "Alt" and vertical ~= 0 then
        switch_frame(vertical > 0 and 1 or -1)
      elseif (kmods == "" or kmods == "Ctrl") and vertical ~= 0 then
        zoom(vertical)
      else
        local pos = swayimg.viewer.get_position()
        swayimg.viewer.set_abs_position(pos.x + math.floor(horizontal * 50),
                                        pos.y + math.floor(vertical * 50))
      end
    end)

    swayimg.viewer.on_key("i", function()
      swayimg.text.visible = not swayimg.text.visible
    end)
    swayimg.viewer.on_key({ "Left", "h" }, function()
      swayimg.viewer.open("prev")
    end)
    swayimg.viewer.on_key({ "Right", "l" }, function()
      swayimg.viewer.open("next")
    end)
    swayimg.viewer.on_key("j", function()
      step_image(0, -1)
    end)
    swayimg.viewer.on_key("k", function()
      step_image(0, 1)
    end)
    swayimg.viewer.on_key("r", function()
      swayimg.viewer.rotate(90)
    end)
    swayimg.viewer.on_key("Shift+r", function()
      swayimg.viewer.rotate(270)
    end)
    swayimg.viewer.on_key("f", function()
      swayimg.viewer.set_fix_scale("fit")
    end)
    swayimg.viewer.on_key("1", function()
      swayimg.viewer.set_fix_scale("real")
    end)
    -- The helper confirms, moves to Trash and lets fsmon drop the entry.
    swayimg.viewer.on_key("Delete", function()
      run_helper("${trashImage}/bin/swayimg-trash")
    end)
    -- Deletion outside the confirmed helper stays bound to nothing.
    swayimg.viewer.on_key({ "Shift+Delete", "d" }, function() end)
    swayimg.viewer.on_key("Ctrl+c", function()
      run_helper("${copyImage}/bin/swayimg-copy-image")
    end)
    swayimg.viewer.on_key("Ctrl+g", function()
      run_helper("${openInGimp}/bin/swayimg-open-in-gimp")
    end)

    swayimg.gallery.on_key("i", function()
      swayimg.text.visible = not swayimg.text.visible
    end)
    -- Gallery deletion and its old shortcuts must not remove files.
    swayimg.gallery.on_key({ "Delete", "Shift+Delete", "d" }, function() end)
  '';

  trashImage = pkgs.writeShellApplication {
    name = "swayimg-trash";
    runtimeInputs = [
      pkgs.zenity
      pkgs.trash-cli
      pkgs.coreutils
    ];
    text = ''
      image="''${1:?swayimg did not provide an image path}"
      if [ ! -f "$image" ]; then
        zenity --error --title='Swayimg' --text='The current image is no longer available.'
        exit 1
      fi
      if zenity --question --title='Move image to Trash?' \
        --text="Move ‘$(basename -- "$image")’ to the Trash?" \
        --ok-label='Move to Trash' --cancel-label='Keep image'; then
        exec trash-put -- "$image"
      fi
    '';
  };

  copyImage = pkgs.writeShellApplication {
    name = "swayimg-copy-image";
    runtimeInputs = [
      pkgs.imagemagick
      pkgs.wl-clipboard
      pkgs.xclip
    ];
    text = ''
      image="''${1:?swayimg did not provide an image path}"
      [ -f "$image" ] || exit 1
      if [ -n "''${WAYLAND_DISPLAY:-}" ]; then
        convert "''${image}[0]" PNG:- | wl-copy --type image/png
      elif [ -n "''${DISPLAY:-}" ]; then
        convert "''${image}[0]" PNG:- | xclip -selection clipboard -t image/png -i
      else
        echo 'No Wayland or X11 clipboard is available.' >&2
        exit 1
      fi
    '';
  };

  openInGimp = pkgs.writeShellApplication {
    name = "swayimg-open-in-gimp";
    runtimeInputs = [
      pkgs.gimp
      pkgs.util-linux
    ];
    text = ''
      image="''${1:?swayimg did not provide an image path}"
      [ -f "$image" ] || exit 1
      # Detach so opening GIMP does not block Swayimg's action loop.
      setsid -f gimp "$image"
    '';
  };
in
{
  programs.swayimg = {
    enable = true;
    initLua = lib.mkIf (palette != null) luaConfig;
  };

  home.packages = [
    trashImage
    copyImage
    openInGimp
  ];
  xdg = {
    mimeApps = {
      enable = true;
      defaultApplications = lib.genAttrs imageTypes (_: [ "swayimg.desktop" ]);
    };

    # The packaged entry has NoDisplay=true. Override the same desktop ID so
    # the viewer is also discoverable in Open With menus.
    desktopEntries.swayimg = {
      name = "Swayimg";
      genericName = "Image Viewer";
      comment = "Browse images and thumbnails";
      exec = "swayimg %F";
      icon = "swayimg";
      terminal = false;
      categories = [
        "Graphics"
        "Viewer"
      ];
      mimeType = imageTypes;
      settings.StartupNotify = "false";
    };
  };

}
