{ den, ... }:
{
  den.aspects.umbriel-session = { host, ... }: {
    homeManager = {
      nixDotfiles.graphicalSessionTargets = [ "graphical-session.target" ];
    };
    provides.${host.name}.includes = [ den.aspects.umbriel-session-host-support ];
  };

  den.aspects.umbriel-session-host-support.nixos.imports = [ ./host.nix ];
}
