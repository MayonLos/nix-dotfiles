{ den, ... }: {
  imports = [ ../../appearance/appearance ];
  den.aspects = {
    neovim = { user, host, ... }: {
      homeManager =
        {
          pkgs,
          config,
          lib,
          editorLanguages,
          ...
        }:
        let
          editor = import ./package.nix {
            inherit pkgs;
            palette = user.appearance;
            nixOptions = {
              flake = user.flakePath;
              host = host.name;
            };
            contributions = editorLanguages;
            # The CLI features install the user's patched lazygit and tmux. Reuse
            # those exact derivations on the editor PATH so the wrapper does not
            # add a second, unpatched copy to the composed closure. The defaults
            # keep `nix/outputs.nix` and the feature checks standalone.
            tools = {
              lazygit = lib.attrByPath [ "programs" "lazygit" "package" ] pkgs.lazygit config;
              tmux = lib.attrByPath [ "programs" "tmux" "package" ] pkgs.tmux config;
            };
          };
        in
        {
          home.packages = [
            editor.normal
            pkgs.trash-cli
          ];
          xdg.configFile."nvim/init.lua".source = "${editor.configDir}/init.lua";
          assertions = [
            {
              assertion = user.appearance != null;
              message = "Select an appearance for the rich Neovim renderer";
            }
          ];
        };
    };
  };
}
