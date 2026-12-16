{ pkgs }:
# SakuraFrp ships its own frpc fork: token login, node protocol and update
# policy live outside upstream frp, so the nixpkgs `frp` package cannot sign
# in to their nodes. The vendor only publishes binaries; pin the download and
# keep the hash here instead of fetching at runtime.
pkgs.stdenvNoCC.mkDerivation (finalAttrs: {
  pname = "sakura-frpc";
  version = "0.51.0-sakura-15.1";

  src = pkgs.fetchurl {
    url = "https://nya.globalslb.net/natfrp/client/frpc/${finalAttrs.version}/frpc_linux_amd64_noupx";
    hash = "sha256-ZYzgG3saslTCeDK4fmRBvYPfFQdXxGP/ALLXUQyyAVE=";
  };

  dontUnpack = true;

  installPhase = ''
    install -Dm755 "$src" "$out/bin/frpc"
  '';

  meta = {
    description = "SakuraFrp client (frp fork with SakuraFrp protocol support)";
    homepage = "https://www.natfrp.com/";
    # Vendor binary distribution; the fork's source tree is not published.
    license = pkgs.lib.licenses.unfree;
    platforms = [ "x86_64-linux" ];
    mainProgram = "frpc";
  };
})
