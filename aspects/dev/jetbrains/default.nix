{ den, ... }: {
  den.aspects = {
    jetbrains = { host, user, ... }: {
      homeManager.imports = [ (import ./jetbrains.nix { palette = user.appearance; }) ];
      provides.${host.name}.includes = [ den.aspects.editing-runtime-host ];
    };
  };
}
