{ den, ... }:
{
  den.aspects.embedded-workbench = { host, ... }: {
    includes = [
      den.aspects.mayon-tools
      # cmake, ninja, pkg-config and host gdb are shared with cpp-support
      # rather than declared twice.
      den.aspects.cpp-build-tools
    ];
    homeManager = { ... }: {
      imports = [ ./home.nix ];
    };
    user.extraGroups = [ "dialout" ];
    provides.${host.name}.includes = [ den.aspects.embedded-workbench-host ];
  };

  # A named host aspect keeps package/rule contributions independent of users.
  den.aspects.embedded-workbench-host.nixos.imports = [
    ./host.nix
  ];
}
