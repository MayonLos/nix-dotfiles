{
  pkgs,
  lib,
  home,
  appearance,
  ...
}:
let
  uosc = builtins.head home.programs.mpv.scripts;
  uoscOptions = home.programs.mpv.scriptOpts.uosc;
  # The check consumes what Home Manager actually renders, not a re-imported
  # copy, so a missing module wiring change fails here.
  swayimgConfig = home.xdg.configFile."swayimg/init.lua".text;
  helper =
    name:
    let
      matches = builtins.filter (package: (package.name or "") == name) home.home.packages;
    in
    if matches == [ ] then
      throw "media check: the media feature no longer installs the ${name} helper"
    else
      builtins.head matches;
  trashHelper = helper "swayimg-trash";
  copyHelper = helper "swayimg-copy-image";
  gimpHelper = helper "swayimg-open-in-gimp";
  # Swayimg 5 takes ARGB (AARRGGBB); the palette stores opaque #RRGGBB.
  argb = value: "0xff${lib.removePrefix "#" value}";
  packageNames = map (package: package.pname or "") home.home.packages;
  # The documented output set; removing one of these must be a deliberate
  # documentation and check change, not a silent package-list edit.
  documentedPackages = [
    "ffmpeg"
    "yt-dlp"
    "streamlink"
    "wl-screenrec"
    "gimp"
    "inkscape"
    "audacity"
    "imagemagick"
    "blender"
    "go-musicfox"
    "swayimg"
    "bilitui-mayon"
  ];
in
assert home.programs.mpv.enable;
assert home.programs.obs-studio.enable;
assert builtins.all (name: builtins.elem name packageNames) documentedPackages;
{
  # The Lua config is executed with a recording mock of the 5.7 binding table,
  # so palette values, layout and callbacks are checked without a Wayland
  # session; the real binary only contributes its version/format list.
  swayimg-image-viewer =
    pkgs.runCommand "swayimg-image-viewer-check"
      {
        nativeBuildInputs = [
          pkgs.lua
          pkgs.swayimg
        ];
      }
      ''
        cat > init.lua <<'SWAYIMG_INIT'
        ${swayimgConfig}
        SWAYIMG_INIT

        # The config uses the 5.x Lua API; a downgrade must fail loudly.
        swayimg --version > version.txt
        grep -q 'swayimg version 5\.' version.txt
        for image_format in gif webp heif avif jxl; do
          grep -qi "$image_format" version.txt
        done

        export TRASH_HELPER="${trashHelper}/bin/swayimg-trash"
        export COPY_HELPER="${copyHelper}/bin/swayimg-copy-image"
        export GIMP_HELPER="${gimpHelper}/bin/swayimg-open-in-gimp"
        for helper_path in "$TRASH_HELPER" "$COPY_HELPER" "$GIMP_HELPER"; do
          test -x "$helper_path"
          grep -F "$helper_path" init.lua > /dev/null
        done
        grep -F '[0]" PNG:-' "$COPY_HELPER" > /dev/null
        grep -F 'set -o pipefail' "$COPY_HELPER" > /dev/null
        grep -F 'zenity --question' "$TRASH_HELPER" > /dev/null
        grep -F 'trash-put' "$TRASH_HELPER" > /dev/null
        if grep -q 'os.remove' init.lua; then
          echo 'generated config must not delete files directly' >&2
          exit 1
        fi

        cat > check.lua <<'SWAYIMG_CHECK'
        local config_path, trash_helper, copy_helper, gimp_helper = ...
        assert(config_path, "usage: check.lua init.lua trash copy gimp")
        for _, value in ipairs({ trash_helper, copy_helper, gimp_helper }) do
          assert(type(value) == "string" and value ~= "", "missing helper argument")
        end

        -- Palette-derived values, injected from the same onedark source the
        -- media feature consumes.
        local EXPECTED = {
          font = "${appearance.fonts.sans}",
          bg = ${argb appearance.bg},
          surface = ${argb appearance.surface},
          selection = ${argb appearance.selection},
          blue = ${argb appearance.blue},
          deep = ${argb appearance.deep},
          brightFg = ${argb appearance.brightFg},
        }

        local calls = {}
        local commands = {}
        local removed = {}
        local observed = { keys = { viewer = {}, gallery = {} } }

        local function record(...)
          calls[#calls + 1] = { ... }
        end

        local function key_binder(mode)
          return function(key, callback)
            assert(type(callback) == "function", "on_key needs a callback")
            local keys = type(key) == "table" and key or { key }
            for _, name in ipairs(keys) do
              assert(type(name) == "string", "on_key key must be a string")
              observed.keys[mode][name] = callback
            end
          end
        end

        local viewer = {
          on_key = key_binder("viewer"),
          on_scroll = function(callback)
            assert(type(callback) == "function", "on_scroll needs a callback")
            observed.scroll = callback
          end,
          open = function(direction)
            record("viewer.open", direction)
            return true
          end,
          rotate = function(angle) record("viewer.rotate", angle) end,
          set_fix_scale = function(name) record("viewer.set_fix_scale", name) end,
          set_abs_scale = function(scale, x, y) record("viewer.set_abs_scale", scale, x, y) end,
          set_abs_position = function(x, y) record("viewer.set_abs_position", x, y) end,
          get_position = function() return { x = 0, y = 0 } end,
          get_image = function() return observed.image end,
          set_window_background = function(color) observed.window_background = color end,
          set_image_background = function(color) observed.solid_background = color end,
          set_image_chessboard = function(size, color1, color2)
            observed.chessboard = { size, color1, color2 }
          end,
          scale = 1.0,
          frame = 0,
        }
        local gallery = { on_key = key_binder("gallery") }
        local swayimg = {
          viewer = viewer,
          gallery = gallery,
          imagelist = {
            add = function(paths) record("imagelist.add", paths) end,
            remove = function(paths) record("imagelist.remove", paths) end,
            clear = function() record("imagelist.clear") end,
          },
          text = {},
          set_window_size = function(width, height) observed.window_size = { width, height } end,
          get_window_size = function() return { width = 1280, height = 800 } end,
          get_mouse_pos = function() return { x = 100, y = 50 } end,
          exit = function(code) record("exit", code) end,
          mode = "viewer",
        }
        _G.swayimg = swayimg

        -- Capture external effects instead of running the helper scripts.
        os.execute = function(command)
          commands[#commands + 1] = command
          return 0
        end
        os.remove = function(path) removed[#removed + 1] = path end

        assert(loadfile(config_path))()

        local function fail(message) error("swayimg config check: " .. message, 2) end
        local function expect(condition, message)
          if not condition then fail(message) end
        end
        local function equal(actual, expected, label)
          expect(actual == expected,
                 label .. ": expected " .. tostring(expected) .. ", got " .. tostring(actual))
        end
        local function callback(mode, key)
          local fn = observed.keys[mode][key]
          expect(type(fn) == "function", "missing " .. mode .. " binding for " .. key)
          return fn
        end
        local function press(mode, key) callback(mode, key)() end

        equal(#commands, 0, "config must not execute helpers while loading")
        equal(#removed, 0, "config must not remove files while loading")
        equal(swayimg.overlay, false, "window overlay")
        equal(swayimg.decoration, false, "window decoration")
        equal(observed.window_size[1], 1280, "window width")
        equal(observed.window_size[2], 800, "window height")
        equal(swayimg.imagelist.order, "numeric", "list order")
        equal(swayimg.imagelist.recursive, false, "recursive list")
        equal(swayimg.imagelist.adjacent, true, "adjacent files")
        equal(swayimg.imagelist.fsmon, true, "file system monitoring")
        equal(swayimg.text.visible, false, "information must start hidden")
        equal(swayimg.text.timeout, 0, "information timeout")
        equal(swayimg.text.font, EXPECTED.font, "font family")
        equal(swayimg.text.size, 15, "font size (11 pt at 96 dpi)")
        equal(swayimg.text.color, EXPECTED.brightFg, "text color")
        equal(swayimg.text.background, EXPECTED.deep, "text background")
        equal(observed.window_background, EXPECTED.bg, "viewer window background")
        equal(observed.solid_background, nil, "transparent images must use the chessboard")
        equal(observed.chessboard[1], 10, "chessboard cell size")
        equal(observed.chessboard[2], 0xff333333, "chessboard first color")
        equal(observed.chessboard[3], 0xff4c4c4c, "chessboard second color")
        equal(swayimg.viewer.default_scale, "optimal", "default scale")
        equal(swayimg.gallery.thumb_size, 128, "thumbnail size")
        equal(swayimg.gallery.padding_size, 12, "thumbnail padding")
        equal(swayimg.gallery.aspect, "fit", "thumbnail aspect")
        equal(swayimg.gallery.window_color, EXPECTED.bg, "gallery window color")
        equal(swayimg.gallery.unselected_color, EXPECTED.surface, "unselected thumbnail color")
        equal(swayimg.gallery.selected_color, EXPECTED.selection, "selected thumbnail color")
        equal(swayimg.gallery.border_color, EXPECTED.blue, "thumbnail border color")
        equal(swayimg.gallery.border_size, 1, "thumbnail border width")

        local blocks = swayimg.viewer.text
        expect(blocks ~= nil, "viewer text scheme is missing")
        equal(#blocks.topleft, 0, "top-left text block")
        equal(#blocks.topright, 0, "top-right text block")
        local bottomleft = table.concat(blocks.bottomleft, "\n")
        for _, field in ipairs({ "{name}", "{frame.width}", "{frame.height}", "{scale}" }) do
          expect(bottomleft:find(field, 1, true) ~= nil, "bottom-left text misses " .. field)
        end
        local bottomright = table.concat(blocks.bottomright, "\n")
        expect(bottomright:find("{list.index}", 1, true) ~= nil,
               "bottom-right text misses the list index")

        for _, key in ipairs({
          "i", "Left", "Right", "h", "l", "j", "k", "r", "Shift+r", "f", "1",
          "Delete", "Ctrl+c", "Ctrl+g", "Shift+Delete", "d",
        }) do
          callback("viewer", key)
        end
        for _, key in ipairs({ "i", "Delete", "Shift+Delete", "d" }) do
          callback("gallery", key)
        end

        -- Information stays visible until toggled again because the timeout
        -- is zero; this exercises both mode toggles.
        press("viewer", "i")
        equal(swayimg.text.visible, true, "viewer i must show information")
        press("viewer", "i")
        equal(swayimg.text.visible, false, "viewer i must hide information")
        press("gallery", "i")
        equal(swayimg.text.visible, true, "gallery i must show information")
        press("gallery", "i")
        equal(swayimg.text.visible, false, "gallery i must hide information")

        calls = {}
        press("viewer", "r")
        press("viewer", "Shift+r")
        equal(#calls, 2, "rotation call count")
        equal(calls[1][1], "viewer.rotate", "r action")
        equal(calls[1][2], 90, "r must rotate right")
        equal(calls[2][2], 270, "Shift+r must rotate left")

        calls = {}
        press("viewer", "f")
        press("viewer", "1")
        equal(calls[1][1], "viewer.set_fix_scale", "f action")
        equal(calls[1][2], "fit", "f must fit the image")
        equal(calls[2][2], "real", "1 must show real size")

        calls = {}
        press("viewer", "Left")
        press("viewer", "h")
        press("viewer", "Right")
        press("viewer", "l")
        equal(#calls, 4, "navigation call count")
        equal(calls[1][2], "prev", "Left must open the previous image")
        equal(calls[2][2], "prev", "h must open the previous image")
        equal(calls[3][2], "next", "Right must open the next image")
        equal(calls[4][2], "next", "l must open the next image")

        calls = {}
        press("viewer", "j")
        press("viewer", "k")
        equal(calls[1][1], "viewer.set_abs_position", "j action")
        equal(calls[1][2], 0, "j horizontal step")
        equal(calls[1][3], -80, "j must step down ten percent")
        equal(calls[2][3], 80, "k must step up ten percent")

        -- Replacing on_scroll drops the upstream handler, so the old
        -- plain-wheel zoom and the upstream modifier cases are reimplemented.
        calls = {}
        observed.scroll("", 0, -1)
        equal(calls[1][1], "viewer.set_abs_scale", "plain wheel zoom")
        expect(math.abs(calls[1][2] - 1.1) < 1e-9, "wheel up must zoom in")
        equal(calls[1][3], 100, "zoom keeps the pointer x")
        equal(calls[1][4], 50, "zoom keeps the pointer y")
        calls = {}
        observed.scroll("Ctrl", 0, 1)
        expect(math.abs(calls[1][2] - 0.9) < 1e-9, "Ctrl wheel down must zoom out")
        calls = {}
        observed.scroll("Shift", 0, -1)
        equal(calls[1][1], "viewer.open", "Shift wheel action")
        equal(calls[1][2], "prev", "Shift wheel up opens the previous image")
        observed.scroll("Shift", 0, 1)
        equal(calls[2][2], "next", "Shift wheel down opens the next image")

        observed.image = { path = "/tmp/frame.png", frames = 3 }
        swayimg.viewer.frame = 0
        observed.scroll("Alt", 0, 1)
        equal(swayimg.viewer.frame, 1, "Alt wheel forward")
        observed.scroll("Alt", 0, 1)
        observed.scroll("Alt", 0, 1)
        equal(swayimg.viewer.frame, 0, "Alt wheel wraps forward")
        observed.scroll("Alt", 0, -1)
        equal(swayimg.viewer.frame, 2, "Alt wheel wraps backward")

        -- Helper invocations must point at the installed absolute store paths
        -- and pass hostile file names as one shell word.
        local hostile = "/tmp/sway img/it's $(touch swayimg-injection-marker); `echo pwned`\nsecond line.png"
        observed.image = { path = hostile, frames = 1 }
        commands = {}
        press("viewer", "Delete")
        press("viewer", "Ctrl+c")
        press("viewer", "Ctrl+g")
        equal(#commands, 3, "helper command count")
        local function shell_argument(command, helper)
          equal(command:sub(1, #helper), helper, "helper absolute path")
          local rest = command:sub(#helper + 1)
          equal(rest:sub(1, 1), " ", "helper argument separator")
          local pipe = assert(io.popen("printf '%s' " .. rest:sub(2)))
          local value = pipe:read("*a")
          expect(pipe:close(), "quoted argument is not a valid shell word")
          return value
        end
        equal(shell_argument(commands[1], trash_helper), hostile, "trash path quoting")
        equal(shell_argument(commands[2], copy_helper), hostile, "copy path quoting")
        equal(shell_argument(commands[3], gimp_helper), hostile, "gimp path quoting")
        local marker = io.open("swayimg-injection-marker", "r")
        expect(marker == nil, "quoting allowed the file name to run a command")
        if marker then marker:close() end

        observed.image = nil
        commands = {}
        press("viewer", "Delete")
        press("viewer", "Ctrl+c")
        press("viewer", "Ctrl+g")
        equal(#commands, 0, "helpers must not run without a current image")

        -- Upstream binds Delete in viewer and gallery; both need explicit
        -- no-ops here because gallery deletion must never touch files.
        observed.image = { path = "/tmp/gallery.png", frames = 1 }
        commands = {}
        removed = {}
        local calls_before = #calls
        for _, key in ipairs({ "Delete", "Shift+Delete", "d" }) do
          press("gallery", key)
        end
        for _, key in ipairs({ "Shift+Delete", "d" }) do
          press("viewer", key)
        end
        equal(#commands, 0, "disabled deletion must not run helper commands")
        equal(#removed, 0, "disabled deletion must not unlink files")
        for index = calls_before + 1, #calls do
          local name = calls[index][1]
          expect(name ~= "imagelist.remove" and name ~= "imagelist.add"
                 and name ~= "imagelist.clear",
                 "disabled deletion must not modify the image list")
        end

        io.write("swayimg config check: all assertions passed\n")
        SWAYIMG_CHECK

        lua check.lua init.lua "$TRASH_HELPER" "$COPY_HELPER" "$GIMP_HELPER"
        touch "$out"
      '';

  mpv-compact-uosc =
    assert uoscOptions.compact_rail == "yes";
    assert uoscOptions.top_bar == "never" && uoscOptions.top_bar_title == "no";
    assert uoscOptions.progress == "never" && uoscOptions.timeline_persistency == "";
    assert uoscOptions.controls == "play-pause,space,menu,fullscreen";
    assert home.programs.mpv.bindings."s" == "script-binding uosc/subtitles";
    assert home.programs.mpv.bindings."a" == "script-binding uosc/audio";
    assert home.programs.mpv.bindings."c" == "script-binding uosc/chapters";
    pkgs.runCommand "mpv-compact-uosc-check"
      {
        nativeBuildInputs = [
          pkgs.mpv
          pkgs.lua
        ];
      }
      ''
        export HOME="$TMPDIR/home"
        mkdir -p "$HOME/.config/mpv/script-opts"
        cat > "$HOME/.config/mpv/script-opts/uosc.conf" <<'OPTS'
        ${pkgs.lib.generators.toKeyValue { } uoscOptions}
        OPTS
        lua ${./resources/test-uosc-subtitle-margin.lua} ${uosc}/share/mpv/scripts/uosc/lib/compact-subtitles.lua
        # Syntax-check every patched Lua file, then load the real script in mpv.
        for file in ${uosc}/share/mpv/scripts/uosc/main.lua ${uosc}/share/mpv/scripts/uosc/elements/*.lua ${uosc}/share/mpv/scripts/uosc/lib/compact-subtitles.lua; do
          luac -p "$file"
        done
        if ! mpv --config-dir="$HOME/.config/mpv" --vo=null --ao=null --frames=3 \
          --script=${uosc}/share/mpv/scripts/uosc \
          'av://lavfi:testsrc=duration=1:size=320x180:rate=24' > mpv.log 2>&1; then
          cat mpv.log
          exit 1
        fi
        if grep -E 'Lua error|stack traceback|unknown element kind|Error parsing option' mpv.log; then
          cat mpv.log
          exit 1
        fi
        cp mpv.log "$out"
      '';
}
