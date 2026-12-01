{ pkgs, nixos, ... }:
let
  service = nixos.systemd.services.mayon-clash;
  user = nixos.services.mayon-clash.user;
  # The data directory is derived from the bound account, not hard-coded.
  data = "${nixos.users.users.${user}.home}/.local/share/mayon-clash";
in
assert service.wantedBy == [ ];
assert service.wants == [ "network-online.target" ];
assert service.serviceConfig.User == nixos.services.mayon-clash.user;
assert service.serviceConfig.RuntimeDirectory == "mayon-clash";
assert service.serviceConfig.RuntimeDirectoryMode == "0700";
assert service.serviceConfig.NoNewPrivileges;
assert service.serviceConfig.ProtectHome == "read-only";
assert service.serviceConfig.ProtectSystem == "strict";
assert service.serviceConfig.PrivateDevices == false;
assert service.serviceConfig.PrivateUsers == false;
assert builtins.elem "AF_UNIX" service.serviceConfig.RestrictAddressFamilies;
assert service.serviceConfig.UMask == "0077";
assert service.serviceConfig.StandardOutput == "null";
assert service.serviceConfig.StandardError == "journal";
assert
  service.serviceConfig.AmbientCapabilities == [
    "CAP_NET_ADMIN"
    "CAP_NET_BIND_SERVICE"
  ];
assert
  service.serviceConfig.CapabilityBoundingSet == [
    "CAP_NET_ADMIN"
    "CAP_NET_BIND_SERVICE"
  ];
# TUN cleanup: preflight PATCHes the core before systemd signals it, so the
# stop timeout must exceed the script's own 15 s construction wait.
assert service.serviceConfig.TimeoutStopSec > 15;
assert service.serviceConfig.TimeoutStartSec >= 60;
assert pkgs.lib.hasInfix "mayon-clash-preflight ${data} " service.serviceConfig.ExecStartPre;
assert pkgs.lib.hasInfix "mayon-clash-preflight stop /run/mayon-clash/mihomo.sock ${data} "
  service.serviceConfig.ExecStop;
assert service.serviceConfig.ReadWritePaths == [ "-${data}" ];
assert service.enable;
assert (service.serviceConfig.Restart or "no") == "no";
# DNS path: resolved owns /etc/resolv.conf, NM pushes per-link DNS into it, and
# the service's unit-scoped polkit grant covers only the three resolve1 calls
# sing-tun makes when the TUN link appears.
assert nixos.services.resolved.enable;
assert !nixos.networking.resolvconf.enable;
assert nixos.networking.networkmanager.enable;
assert nixos.networking.networkmanager.dns == "systemd-resolved";
assert !nixos.systemd.services.NetworkManager-wait-online.enable;
assert nixos.security.polkit.enable;
assert pkgs.lib.hasInfix (builtins.toJSON user) nixos.security.polkit.extraConfig;
assert pkgs.lib.hasInfix "org.freedesktop.systemd1.manage-units" nixos.security.polkit.extraConfig;
assert pkgs.lib.hasInfix "mayon-clash.service" nixos.security.polkit.extraConfig;
assert pkgs.lib.hasInfix "org.freedesktop.resolve1.set-dns-servers"
  nixos.security.polkit.extraConfig;
assert pkgs.lib.hasInfix "org.freedesktop.resolve1.set-domains" nixos.security.polkit.extraConfig;
assert pkgs.lib.hasInfix "org.freedesktop.resolve1.set-default-route"
  nixos.security.polkit.extraConfig;
assert builtins.elem "mayon-clash" nixos.networking.firewall.trustedInterfaces;
assert nixos.networking.nftables.enable;
assert nixos.networking.enableIPv6;
assert !(nixos.systemd.services.nix-daemon.environment ? HTTPS_PROXY);
{
  laptop-network = pkgs.runCommand "laptop-network-check" { } "touch $out";
  mayon-clash-vm = pkgs.testers.runNixOSTest {
    name = "mayon-clash-manual";
    nodes.machine = { pkgs, lib, ... }: {
      imports = [ ./native-clash.nix ];
      virtualisation.memorySize = 2048;
      virtualisation.cores = 2;
      users.users.trial = {
        isNormalUser = true;
        uid = 1000;
      };
      services.mayon-clash.user = "trial";
      # Match production: TUN traffic must pass the nftables rpfilter.
      networking.nftables.enable = true;
      networking.dhcpcd.denyInterfaces = [ "mayon-clash" ];
      environment.systemPackages = [
        pkgs.mayonTui.clash
        pkgs.curl
        pkgs.python3
        pkgs.bind.dnsutils
      ];
      systemd.services = {
        # force: synthetic VM diagnostics only; production suppresses core stdout to protect credentials.
        mayon-clash.serviceConfig.StandardOutput = lib.mkForce "journal";
        unrelated.script = "sleep infinity";
        synthetic-subscription = {
          wantedBy = [ "multi-user.target" ];
          serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${./tests/subscription-server.py}";
        };
      };
    };
    testScript = builtins.readFile ./tests/native-vm.py;
  };
}
