{ den, ... }:
{
  den.aspects.umbriel-session = { host, user, ... }: {
    homeManager.imports = [ (import ./home.nix { palette = user.appearance; }) ];
    provides.${host.name}.includes = [ den.aspects.umbriel-session-host-support ];
  };

  den.aspects.umbriel-session-host-support.nixos.imports = [ ./host.nix ];
}
