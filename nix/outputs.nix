_: {
  perSystem =
    { pkgs, ... }:
    let
      palette = import ../aspects/appearance/appearance/onedark.nix;
      contributions =
        builtins.attrValues
          (import ../aspects/dev/languages/contract.nix { inherit (pkgs) lib; }).defaults;
      mkNeovim =
        extra:
        import ../aspects/dev/neovim/package.nix (
          {
            inherit
              pkgs
              palette
              contributions
              ;
          }
          // extra
        );
      neovim = mkNeovim { };
      # Same factory without the debug tool closure: debug actions report the
      # missing profile instead of failing. Useful for remote/minimal hosts.
      neovim-minimal = mkNeovim { profile = "minimal"; };
    in
    {
      packages = {
        neovim = neovim.normal;
        neovim-dev = neovim.dev;
        neovim-minimal = neovim-minimal.normal;
      };
    };
}
