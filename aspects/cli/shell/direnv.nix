_:

{
  programs.direnv = {
    enable = true;
    # The zsh hook is rendered and zcompiled in zsh.nix (integrations); Home
    # Manager's own `eval "$(direnv hook zsh)"` would fork direnv per start.
    enableZshIntegration = false;
    nix-direnv.enable = true;
  };
}
