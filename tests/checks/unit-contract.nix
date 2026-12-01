{
  lib,
  pkgs,
  home,
  nixos,
  ...
}:
let
  # systemd silently ignores dependencies on units that do not exist: a typo or
  # a renamed unit leaves the ordering/requirement dead without failing the
  # build. Validate the Home Manager user graph and its Home Manager activation
  # DAG against the units that are actually declared, and prove the detector
  # rejects a dangling reference before trusting the real result.
  suffixes = {
    services = "service";
    sockets = "socket";
    timers = "timer";
    paths = "path";
    targets = "target";
    slices = "slice";
    mounts = "mount";
    automounts = "automount";
  };
  entriesOf =
    sets:
    lib.concatLists (
      lib.mapAttrsToList (
        kind: suffix:
        map (name: {
          name = "${name}.${suffix}";
          unit = sets.${kind}.${name};
        }) (builtins.attrNames (sets.${kind} or { }))
      ) suffixes
    );
  declaredOf = sets: map (entry: entry.name) (entriesOf sets);
  homeSets = home.systemd.user or { };
  systemSets = nixos.systemd.user or { };
  # NixOS exposes raw user units (pipewire, dbus, ...) both per kind and as
  # already-suffixed names under systemd.user.units; system targets may depend
  # on the latter.
  declaredUnits = lib.unique (
    declaredOf homeSets
    ++ declaredOf systemSets
    ++ builtins.attrNames ((nixos.systemd.user or { }).units or { })
  );
  # Standard user-manager targets shipped by systemd itself. Anything else has
  # to be declared by Home Manager or NixOS above.
  builtinUnits = [
    "basic.target"
    "default.target"
    "exit.target"
    "graphical-session.target"
    "graphical-session-pre.target"
    "multi-user.target"
    "network-online.target"
    "network.target"
    "paths.target"
    "shutdown.target"
    "slices.target"
    "sockets.target"
    "sysinit.target"
    "timers.target"
    "xdg-desktop-autostart.target"
  ];
  unitRefs =
    unit:
    let
      install = unit.Install or { };
      deps = unit.Unit or { };
    in
    lib.concatLists (
      map (key: install.${key} or [ ]) [
        "WantedBy"
        "RequiredBy"
      ]
      ++ map (key: deps.${key} or [ ]) [
        "After"
        "Before"
        "BindsTo"
        "Conflicts"
        "PartOf"
        "PropagatesReloadTo"
        "Requisite"
        "Requires"
        "UpheldBy"
        "Wants"
      ]
    );
  firstToken =
    command: builtins.head (builtins.filter (part: part != "") (lib.splitString " " command));
  absoluteCommand =
    command:
    let
      token = firstToken command;
      stripped = if lib.hasPrefix "-" token then lib.removePrefix "-" token else token;
    in
    lib.hasPrefix "/" stripped;
  execCommands =
    unit:
    let
      execStart = unit.Service.ExecStart or [ ];
    in
    if builtins.isList execStart then execStart else [ execStart ];
  socketOf =
    unit:
    let
      socket = unit.Socket or { };
      timer = unit.Timer or { };
    in
    socket.Service or timer.Unit or null;

  # Check one unit set + activation DAG. `diagnose` is also the negative fixture
  # entry point, so it must not depend on the real config.
  diagnose =
    extraDeclared: sets: activationSet:
    let
      entries = entriesOf sets;
      declared = map (entry: entry.name) entries ++ extraDeclared ++ builtinUnits;
      activationNames = builtins.attrNames activationSet;
      edges =
        name:
        let
          entry = activationSet.${name} or null;
        in
        if builtins.isAttrs entry then (entry.after or [ ]) ++ (entry.before or [ ]) else [ ];
      cyclic =
        name:
        let
          reachable = builtins.genericClosure {
            startSet = map (ref: { key = ref; }) (edges name);
            operator =
              item:
              map (ref: { key = ref; }) (
                builtins.filter (ref: builtins.elem ref activationNames) (edges item.key)
              );
          };
        in
        builtins.any (item: item.key == name) reachable;
      services = map (entry: entry.name) (
        builtins.filter (entry: lib.hasSuffix ".service" entry.name) entries
      );
    in
    lib.concatLists (
      map (
        entry:
        map (ref: "unit-contract: ${entry.name} references unknown unit ${ref}") (
          builtins.filter (ref: !(builtins.elem ref declared)) (unitRefs entry.unit)
        )
        ++ lib.optional (
          let
            target = socketOf entry.unit;
          in
          target != null && !(builtins.elem target services)
        ) "unit-contract: ${entry.name} points at an undeclared service"
        ++ map (command: "unit-contract: ${entry.name} has relative ExecStart: ${command}") (
          builtins.filter (command: !(absoluteCommand command)) (execCommands entry.unit)
        )
      ) entries
    )
    ++ lib.concatMap (
      name:
      map (ref: "unit-contract: activation ${name} orders itself against unknown step ${ref}") (
        builtins.filter (ref: !(builtins.elem ref activationNames)) (edges name)
      )
      ++ lib.optional (cyclic name) "unit-contract: activation DAG cycle through ${name}"
    ) activationNames;

  activation = home.home.activation or { };
  errors = diagnose declaredUnits homeSets activation;

  # Negative fixtures: the same function must flag deliberately broken input.
  fixtureSets = {
    services = {
      demo = {
        Unit.Requires = [ "ghost.service" ];
        Service.ExecStart = [ "relative-command --flag" ];
      };
    };
    sockets = {
      demo = {
        Socket.Service = "missing.service";
      };
    };
  };
  fixtureActivation = {
    first.after = [ "missing-step" ];
    loop-a.after = [ "loop-b" ];
    loop-b.after = [ "loop-a" ];
  };
  fixtureErrors = diagnose [ ] fixtureSets fixtureActivation;
  selfTestPassed =
    builtins.any (message: lib.hasInfix "ghost.service" message) fixtureErrors
    && builtins.any (message: lib.hasInfix "undeclared service" message) fixtureErrors
    && builtins.any (message: lib.hasInfix "relative-command" message) fixtureErrors
    && builtins.any (message: lib.hasInfix "missing-step" message) fixtureErrors
    && builtins.any (message: lib.hasInfix "cycle through loop-a" message) fixtureErrors;

  report = pkgs.writeText "unit-contract.json" (
    builtins.toJSON {
      inherit declaredUnits;
      homeUnits = declaredOf homeSets;
      activationSteps = builtins.attrNames activation;
      inherit errors;
    }
  );
in
{
  unit-contract =
    assert lib.assertMsg selfTestPassed
      "unit-contract self-test: negative fixtures were not all detected: ${builtins.toJSON fixtureErrors}";
    assert lib.assertMsg (errors == [ ]) "unit-contract failures:\n${lib.concatStringsSep "\n" errors}";
    pkgs.runCommand "unit-contract-check" { } ''
      cp ${report} "$out"
    '';
}
