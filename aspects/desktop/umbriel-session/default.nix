{ den, ... }:
{
  den.aspects.umbriel-session = { host, user, ... }: {
    homeManager = {
      imports = [ (import ./home.nix { palette = user.appearance; }) ];
      nixDotfiles.graphicalSessionTargets = [ "graphical-session.target" ];
    };
    provides.${host.name}.includes = [ den.aspects.umbriel-session-host-support ];
  };

  den.aspects.umbriel-session-host-support.nixos.imports = [ ./host.nix ];
}
