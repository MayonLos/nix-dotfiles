{ user }:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  enabled = user.avatar != null && user.appearance != null;
  avatar = import ./package.nix {
    inherit pkgs;
    name = user.avatar.name;
    initial = user.avatar.initial;
    palette = user.appearance;
  };
  faceSource = "${config.xdg.dataHome}/nix-dotfiles/${user.avatar.name}-avatar.png";
in
{
  # The avatar aspect is selected by a binding, so missing entity data is a
  # binding mistake; report it instead of failing on `null.avatar.name`.
  assertions = [
    {
      assertion = user.avatar != null;
      message = "Select user.avatar data when the avatar feature is included";
    }
    {
      assertion = user.appearance != null;
      message = "Select a user appearance for the generated avatar palette";
    }
  ];

  # Guard the outputs too: Home Manager assertions are not necessarily forced
  # before another option dereferences user.avatar, so without the guard the
  # eval would die on null before the message above can be reported.
  xdg.dataFile = lib.mkIf enabled {
    # Use a stable managed target: future generations refresh the PNG
    # without guessing ownership from an existing file's store basename.
    "nix-dotfiles/${user.avatar.name}-avatar.png".source = avatar;
  };
  home.activation.seedMayonAvatar = lib.mkIf enabled (
    lib.hm.dag.entryAfter [ "linkGeneration" ] ''
      face="$HOME/.face"
      if [ ! -e "$face" ] && [ ! -L "$face" ]; then
        run ln -s ${lib.escapeShellArg faceSource} "$face"
      fi
    ''
  );
}
