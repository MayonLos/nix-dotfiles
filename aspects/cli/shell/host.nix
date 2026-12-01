_:

{
  programs = {
    zsh = {
      enable = true;

      # The interactive shell runs its own guarded compinit (zsh.nix) after
      # adding its plugin directories to fpath. /etc/zshrc's global compinit
      # would audit the same completion path a second time and write the same
      # dump, adding ~22 ms to every interactive start. The NixOS option
      # exists exactly for a shell that extends fpath and calls compinit
      # itself; see completionInit.
      enableGlobalCompInit = false;
    };

    # Replaced by nix-index (Home Manager). The default handler uses a stale
    # database and would otherwise override nix-index's shell hook.
    command-not-found.enable = false;
  };
}
