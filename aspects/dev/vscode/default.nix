{ den, ... }: {
  den.aspects = {
    vscode = { host, user, ... }: {
      homeManager.imports = [ (import ./vscode.nix { palette = user.appearance; }) ];
      provides.${host.name}.includes = [ den.aspects.editing-runtime-host ];
    };
  };
}
