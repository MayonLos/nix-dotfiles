{ inputs, pkgs }:
let
  inherit (pkgs) lib;
  system = "x86_64-linux";
  palette = import ../../aspects/appearance/appearance/onedark.nix;

  # Public fixture facts only. These values make the actual compositor/session
  # modules evaluable; the fixture does not represent another deployable host.
  hostFacts = {
    inherit system;
    gpu = {
      intelBusId = "PCI:0:2:0";
      nvidiaBusId = "PCI:1:0:0";
    };
    display = {
      name = "eDP-1";
      scale = 1.5;
      width = 2560;
      height = 1600;
      refresh = 165.002;
      x11Dpi = 144;
    };
  };

  bindings = [
    "alice@hostA"
    "bob@hostA"
    "alice@hostB"
    "bob@hostB"
  ];

  evaluate =
    selected:
    (inputs.flake-parts.lib.mkFlake { inherit inputs; } (
      # Den's root API is captured at mkFlake scope; aspect module args do not
      # contain this registry.
      { den, ... }:
      {
        imports = [
          inputs.den.flakeModule
          ../../aspects/appearance/appearance
          ../../aspects
        ];

        den = {
          systems = [ system ];
          schema.user.classes = [ "homeManager" ];

          hosts.${system} = lib.genAttrs [ "hostA" "hostB" ] (_: {
            appearance = palette;
            facts = hostFacts;
            avatar = {
              name = "alice";
              initial = "A";
            };
            users = {
              # Exercise two independent user preferences while both share the
              # same host-level compositor support.
              alice.avatar = {
                name = "alice";
                initial = "A";
              };
              alice.appearance = palette // {
                reducedMotion = true;
              };
              bob.appearance = palette // {
                reducedMotion = false;
              };
            };
            instantiate =
              args:
              inputs.nixpkgs.lib.nixosSystem (
                args
                // {
                  inherit pkgs;
                  specialArgs = (args.specialArgs or { }) // {
                    inherit inputs hostFacts;
                  };
                }
              );
          });

          default = {
            nixos = {
              system.stateVersion = "26.05";
              boot.loader.grub.enable = false;
              fileSystems."/" = {
                device = "none";
                fsType = "tmpfs";
              };
              home-manager.useGlobalPkgs = true;
              home-manager.extraSpecialArgs = {
                inherit inputs hostFacts;
              };
            };
            homeManager.home.stateVersion = "26.05";
          };

          aspects = lib.genAttrs bindings (
            binding:
            let
              user = builtins.head (lib.splitString "@" binding);
            in
            {
              user.isNormalUser = true;
              homeManager = {
                home.username = user;
                home.homeDirectory = "/home/${user}";
              };
              includes = map (name: den.aspects.${name}) (selected.${binding} or [ ]);
            }
          );
        };
      }
    )).nixosConfigurations;

  session = [
    "interactive-session"
    "umbriel-session"
  ];
  aliceOnly = evaluate { "alice@hostA" = session; };
  sharedHost = evaluate {
    "alice@hostA" = session;
    "bob@hostA" = session;
  };
  afterLastConsumerRemoved = evaluate { };
  avatarOnly = evaluate { "alice@hostA" = [ "avatar" ]; };

  host = configs: name: configs.${name}.config;
  home =
    configs: hostName: user:
    (host configs hostName).home-manager.users.${user};

  hasHomeUnit = hm: name: builtins.hasAttr name hm.systemd.user.services;
  # The unified shell: Noctalia plus its two session companions. Other
  # desktop shell units are intentionally not selected.
  desktopUnits = [
    "noctalia"
    "polkit-gnome-authentication-agent-1"
    "clipboard-bridge"
    "fcitx5-daemon"
  ];
  hasAllDesktopUnits = hm: builtins.all (hasHomeUnit hm) desktopUnits;
  hasNoDesktopUnits = hm: builtins.all (name: !(hasHomeUnit hm name)) desktopUnits;
  hasInputGroup = config: user: builtins.elem "input" config.users.users.${user}.extraGroups;
  hasPackage = hm: name: builtins.any (package: (package.pname or "") == name) hm.home.packages;

  selectedHost = host aliceOnly "hostA";
  unselectedHost = host aliceOnly "hostB";
  sharedHostConfig = host sharedHost "hostA";
  selectedHome = home aliceOnly "hostA" "alice";
  unselectedHome = home aliceOnly "hostA" "bob";
  sharedAliceHome = home sharedHost "hostA" "alice";
  sharedBobHome = home sharedHost "hostA" "bob";
  hostBHome = home aliceOnly "hostB" "alice";
  hostBBobHome = home aliceOnly "hostB" "bob";
  sharedAliceUmbriel = sharedAliceHome.xdg.configFile."umbriel/config.toml".source;
  sharedBobUmbriel = sharedBobHome.xdg.configFile."umbriel/config.toml".source;
  sharedAliceNoctalia = sharedAliceHome.xdg.configFile."noctalia/config.toml".source;
  sharedBobNoctalia = sharedBobHome.xdg.configFile."noctalia/config.toml".source;

  results = {
    fontRolesAndCursorReachTheirConsumers =
      selectedHost.fonts.fontconfig.defaultFonts.monospace == [ palette.fonts.mono ]
      && selectedHome.gtk.font.name == palette.fonts.sans
      # fcitx5 owns a writable config dir now: the profile and classicui.conf
      # are activation seeds.
      && selectedHome.home.activation ? seedFcitx5Profile
      && selectedHome.home.activation ? seedFcitx5ClassicUi
      && selectedHome.home.pointerCursor.name == palette.cursor.name
      && selectedHome.home.pointerCursor.size == palette.cursor.size
      && selectedHome.gtk.iconTheme.name == palette.iconTheme
      && selectedHome.xresources.properties."Xft.dpi" == hostFacts.display.x11Dpi;

    audioActivationIsBindingScoped =
      selectedHost.systemd.user.sockets.pipewire.wantedBy == [ ]
      && selectedHost.systemd.user.sockets.pipewire-pulse.wantedBy == [ ]
      && builtins.elem "pipewire.socket" selectedHome.systemd.user.targets.graphical-session.Unit.Wants
      && !(unselectedHome.systemd.user.targets ? graphical-session);

    browserIntegrationRequiresBrowserSelection = !(hasPackage selectedHome "firefox");

    selectedUserGetsDesktopAndInputAuthorization =
      selectedHost.programs.umbriel.enable
      && !(selectedHost.programs.mango.enable or false)
      && selectedHost.services.pipewire.enable
      && selectedHost.xdg.portal.enable

      &&
        selectedHost.fonts.fontconfig.defaultFonts.sansSerif == [
          palette.fonts.sans
          palette.fonts.cjk
        ]
      && selectedHome.i18n.inputMethod.enable
      && hasAllDesktopUnits selectedHome
      && hasInputGroup selectedHost "alice";

    selectionDoesNotCrossUsersOrHosts =
      selectedHost.programs.umbriel.enable
      && !hasInputGroup selectedHost "bob"
      && hasNoDesktopUnits unselectedHome
      && !unselectedHome.i18n.inputMethod.enable
      && !hasInputGroup unselectedHost "alice"
      && !(unselectedHost.programs.umbriel.enable or false)
      && !unselectedHost.services.pipewire.enable
      && !unselectedHost.xdg.portal.enable
      && hasNoDesktopUnits hostBHome
      && hasNoDesktopUnits hostBBobHome;

    sharedHostSupportIsDeliveredOnceForBothConsumers =
      sharedHostConfig.programs.umbriel.enable
      && sharedHostConfig.services.pipewire.enable
      && sharedHostConfig.xdg.portal.enable

      && builtins.all (user: hasInputGroup sharedHostConfig user) [
        "alice"
        "bob"
      ]
      && builtins.all (user: hasAllDesktopUnits (home sharedHost "hostA" user)) [
        "alice"
        "bob"
      ]
      # The reduced-motion preference must reach the generated shell config:
      # both users share the same palette and session, so the derivations may
      # only differ through that preference.
      && sharedAliceNoctalia.outPath != sharedBobNoctalia.outPath
      && sharedAliceUmbriel.outPath == sharedBobUmbriel.outPath
      && !((host sharedHost "hostB").programs.umbriel.enable or false);

    desktopDoesNotSelectLoginScreen =
      !(selectedHost.services.greetd.enable or false)
      && !((host sharedHost "hostA").services.greetd.enable or false)
      && !((host afterLastConsumerRemoved "hostA").services.greetd.enable or false);

    unselectedHostHasNoSecretProxyOrDeviceAuthorization =
      !(unselectedHost ? sops)
      && !(unselectedHost.systemd.services.nix-daemon.environment ? https_proxy)
      && !(unselectedHost.systemd.services.nix-daemon.environment ? http_proxy)
      && unselectedHost.users.users.alice.extraGroups == [ ]
      && unselectedHost.users.users.bob.extraGroups == [ ];

    removingLastConsumerRemovesHostSupport =
      !((host afterLastConsumerRemoved "hostA").programs.umbriel.enable or false)
      && !(host afterLastConsumerRemoved "hostA").services.pipewire.enable
      && !(host afterLastConsumerRemoved "hostA").xdg.portal.enable
      && hasNoDesktopUnits (home afterLastConsumerRemoved "hostA" "alice")
      && hasNoDesktopUnits (home afterLastConsumerRemoved "hostA" "bob");

    avatarDoesNotSelectSession =
      (home avatarOnly "hostA" "alice").xdg.dataFile ? "nix-dotfiles/alice-avatar.png"
      && !((home avatarOnly "hostA" "alice").programs.swaylock.enable or false);

  };

  # Execute the real palette seed against a temporary XDG home, never the
  # fixture account's /home path.
  qtSeed = pkgs.writeText "qt-palette-seed.sh" (
    lib.replaceStrings [ selectedHome.xdg.configHome ] [ "$XDG_CONFIG_HOME" ]
      selectedHome.home.activation.seedQt6ctPalette.data
  );
  qtFontMigration = pkgs.writeText "qt-font-migration.sh" (
    lib.replaceStrings [ selectedHome.xdg.configHome ] [ "$XDG_CONFIG_HOME" ]
      selectedHome.home.activation.migrateQt6ctFonts.data
  );
  passed = lib.all (value: value) (builtins.attrValues results);
  report = pkgs.writeText "den-interactive-session-composition.json" (builtins.toJSON results);
in
assert lib.assertMsg passed
  "Interactive-session composition failures: ${
    builtins.toJSON (lib.filterAttrs (_: value: !value) results)
  }";
pkgs.runCommand "den-interactive-session-composition" { nativeBuildInputs = [ pkgs.python3 ]; } ''
  export HOME="$TMPDIR/home" XDG_CONFIG_HOME="$TMPDIR/config" XDG_CACHE_HOME="$TMPDIR/cache" XDG_STATE_HOME="$TMPDIR/state" XDG_DATA_HOME="$TMPDIR/data"
  mkdir -p "$HOME" "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME" "$XDG_STATE_HOME" "$XDG_DATA_HOME"
  mkdir -p "$out"
  cp ${report} "$out/results.json"
  run() { "$@"; }
  source ${qtSeed}
  python3 - "$XDG_CONFIG_HOME/qt6ct/colors/one-dark.conf" '${palette.bg}' <<'PY_QT'
  import configparser, re, sys
  from pathlib import Path
  path = Path(sys.argv[1])
  palette = configparser.ConfigParser()
  palette.read(path)
  for group in ("active_colors", "disabled_colors", "inactive_colors"):
      colors = [value.strip() for value in palette["ColorScheme"][group].split(",")]
      assert len(colors) == 22 and all(re.fullmatch(r"#[0-9a-fA-F]{6}", value) for value in colors)
  assert sys.argv[2] in palette["ColorScheme"]["active_colors"]
  path.write_text("existing GUI-owned palette\n")
  PY_QT
  source ${qtSeed}
  grep -Fx 'existing GUI-owned palette' "$XDG_CONFIG_HOME/qt6ct/colors/one-dark.conf" > "$out/qt-seed-preserves-existing.txt"
  mkdir -p "$XDG_CONFIG_HOME/qt6ct"
  cat > "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf" <<'QT_OLD'
  [Appearance]
  style=CustomStyle
  [Fonts]
  general=Noto Sans CJK SC,11,-1,5,400,0,0,0,0,0
  fixed=JetBrainsMono Nerd Font,11,-1,5,400,0,0,0,0,0
  [Unknown]
  value=keep me
  QT_OLD
  source ${qtFontMigration}
  cp "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf" "$out/qt-font-migrated.conf"
  grep -Fx 'general="${palette.fonts.sans},10.5,-1,5,50,0,0,0,0,0"' "$out/qt-font-migrated.conf"
  grep -Fx 'fixed="${palette.fonts.mono},11,-1,5,50,0,0,0,0,0"' "$out/qt-font-migrated.conf"
  grep -Fx 'style=CustomStyle' "$out/qt-font-migrated.conf"
  grep -Fx 'value=keep me' "$out/qt-font-migrated.conf"
  source ${qtFontMigration}
  cmp "$out/qt-font-migrated.conf" "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf"
  sed -i 's/^general=.*/general=User Choice,12,-1,5,400,0,0,0,0,0/' "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf"
  cp "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf" "$out/qt-font-custom.conf"
  source ${qtFontMigration}
  cmp "$out/qt-font-custom.conf" "$XDG_CONFIG_HOME/qt6ct/qt6ct.conf"
  # Validate both generated session configs with the real compositor parser;
  # the derivation difference above covers the reduced-motion branch.
  for config in ${sharedAliceUmbriel} ${sharedBobUmbriel}; do
    if ! ${sharedHostConfig.programs.umbriel.package}/bin/umbriel config validate -c "$config"; then
      echo "Umbriel rejected a generated fixture config: $config" >&2
      exit 1
    fi
  done
''
