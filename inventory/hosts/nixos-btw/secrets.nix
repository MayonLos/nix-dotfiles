{ config, ... }:
let
  # Runtime secrets are only read by the bound account. Keep the group root
  # instead of the account's shared `users` group so that a future mode
  # widening cannot silently expose them to every local account.
  userSecret = {
    owner = "mayon";
    group = "root";
    mode = "0400";
  };
in
{
  sops = {
    defaultSopsFile = ../../../secrets/secrets.yaml;
    validateSopsFiles = true;
    # The host age recipient in .sops.yaml is derived from this SSH key. Do
    # not import the unused RSA host key into the age key file as well.
    age.sshKeyPaths = [ "/etc/ssh/ssh_host_ed25519_key" ];
    gnupg.sshKeyPaths = [ ];

    secrets = {
      deepseek-api-key = userSecret;
      opencode-go-api-key = userSecret;
      github-token = userSecret;
    };

    # access-tokens cannot live in nix.settings: every module ends up
    # world-readable in /nix/store. Render it into a fragment that
    # /etc/nix/nix.conf !includes instead (see this host's nix.extraOptions below).
    templates."nix-access-tokens.conf" = {
      content = "access-tokens = github.com=${config.sops.placeholder.github-token}\n";
      owner = "mayon";
      group = "root";
      mode = "0400";
      # nix-daemon reads nix.conf once at startup, so a rotated token would
      # otherwise stay stale until the daemon is restarted by hand.
      restartUnits = [ "nix-daemon.service" ];
    };
  };
  nix.extraOptions = "!include ${config.sops.templates."nix-access-tokens.conf".path}\n";
}
