_: {
  networking = {
    networkmanager.enable = true;
    enableIPv6 = true;
    # The NixOS firewall and libvirt's NAT backend (it follows this switch)
    # use nftables instead of the legacy iptables frontend.
    nftables.enable = true;
    # 26.11 changed the firewall default from "strict" to "loose". The Clash
    # TUN and its fwmark routes are asymmetric, so keep the loose behaviour
    # explicitly instead of inheriting a default that may change again.
    firewall.checkReversePath = "loose";
  };

  systemd.services.NetworkManager-wait-online.enable = false;
}
