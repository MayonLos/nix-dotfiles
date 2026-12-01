{
  lib,
  pkgs,
  home,
  appearance,
  ...
}:
let
  # Keep the palette a single source of color truth: roles must be valid
  # lowercase hex, the ANSI order must stay the terminal contract, and the
  # generated core configs may only use palette values (no independent
  # hard-coded colors that silently ignore a theme change).
  hexRoles = [
    "black"
    "bg"
    "surface"
    "selection"
    "border"
    "deep"
    "fg"
    "muted"
    "purple"
    "green"
    "orange"
    "blue"
    "yellow"
    "cyan"
    "red"
    "brightFg"
  ];
  # 0-7 normal ANSI, 8-15 bright; the terminal expects exactly this mapping.
  ansiRoles = [
    "black"
    "red"
    "green"
    "yellow"
    "blue"
    "purple"
    "cyan"
    "fg"
    "border"
    "red"
    "green"
    "yellow"
    "blue"
    "purple"
    "cyan"
    "brightFg"
  ];
  ansi = import ../../aspects/appearance/appearance/ansi.nix appearance;
  hexPattern = "#[0-9a-f]{6}";
  paletteValues = lib.unique (builtins.attrValues appearance);
  paletteHexes = builtins.filter (
    value: builtins.isString value && builtins.match hexPattern value != null
  ) paletteValues;
  coreConfigs = [
    "kitty/kitty.conf"
    "tmux/tmux.conf"
    "gtk-3.0/gtk.css"
    "gtk-4.0/gtk.css"
    "mpv/mpv.conf"
  ];
  coreTexts = map (
    name:
    let
      entry = home.xdg.configFile.${name} or { };
      text = entry.text or "";
    in
    {
      inherit name text;
    }
  ) coreConfigs;
  tokens = text: builtins.filter builtins.isString (builtins.split "[^0-9A-Za-z_#]+" text);
  hexesIn = text: builtins.filter (value: builtins.match hexPattern value != null) (tokens text);

  strayColors = palette: text: builtins.filter (color: !(builtins.elem color palette)) (hexesIn text);

  roleErrors =
    palette:
    map (role: "palette role ${role} is not lowercase #rrggbb") (
      builtins.filter (role: builtins.match hexPattern palette.${role} == null) hexRoles
    )
    ++ lib.optionals (
      builtins.length (
        lib.unique (
          map (role: palette.${role}) [
            "bg"
            "deep"
            "surface"
            "selection"
            "fg"
            "muted"
            "brightFg"
          ]
        )
      ) != 7
    ) [ "palette surface/text roles are not distinct" ]
    ++ lib.optionals (
      !(builtins.isString palette.name)
      || palette.name != "onedark"
      || !(builtins.isBool palette.reducedMotion)
      || !(builtins.isString palette.iconTheme)
      || palette.iconTheme == ""
      || !(builtins.isAttrs palette.fonts)
      || !(builtins.isAttrs palette.cursor)
      || !(builtins.isInt palette.cursor.size)
      || palette.cursor.size <= 0
      || !(builtins.isString palette.cursor.name)
      || palette.cursor.name == ""
    ) [ "palette metadata is incomplete" ]
    ++ map (font: "palette font role ${font} is empty") (
      builtins.filter
        (font: !(builtins.hasAttr font (palette.fonts or { })) || palette.fonts.${font} == "")
        [
          "sans"
          "cjk"
          "mono"
          "serif"
        ]
    )
    ++ lib.optionals (map (role: palette.${role}) ansiRoles != ansi) [
      "ANSI 16-color mapping no longer follows the terminal role order"
    ];

  configErrors = lib.concatMap (
    config:
    if config.text == "" then
      [ "generated config ${config.name} is missing or not text" ]
    else if hexesIn config.text == [ ] then
      [ "generated config ${config.name} contains no palette color" ]
    else
      map (color: "generated config ${config.name} hard-codes non-palette color ${color}") (
        strayColors paletteHexes config.text
      )
  ) coreTexts;

  # Negative fixtures: each audit must reject deliberately broken input.
  selfTestPassed =
    roleErrors (appearance // { blue = "61afef"; }) != [ ]
    && strayColors paletteHexes "color: #123456;" == [ "#123456" ]
    && strayColors paletteHexes "color: ${appearance.blue};" == [ ];
  errors = roleErrors appearance ++ configErrors;
  report = pkgs.writeText "palette-invariants.json" (
    builtins.toJSON {
      inherit
        hexRoles
        ansiRoles
        paletteHexes
        errors
        ;
      configs = map (config: {
        inherit (config) name;
        colors = lib.unique (hexesIn config.text);
      }) coreTexts;
    }
  );
in
{
  palette-invariants =
    assert lib.assertMsg selfTestPassed "palette-invariants: negative fixtures were not detected";
    assert lib.assertMsg (
      errors == [ ]
    ) "palette-invariants failures:\n${lib.concatStringsSep "\n" errors}";
    pkgs.runCommand "palette-invariants-check" { } ''
      cp ${report} "$out"
    '';
}
