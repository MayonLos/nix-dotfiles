{
  description = "Den-based NixOS and Home Manager configuration";

  inputs = {
    # Root stable channel; no follows. Used once per system in nix/pkgs.nix.
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";

    # Den v0.19.0 pin; Den has no flake inputs, so there are no follows to mirror.
    den.url = "github:denful/den/37eb88ce28a9e42d5b367b967a9097030ff4f665"; # v0.19.0

    # Module library follows stable to share the root lib version.
    flake-parts = {
      url = "github:hercules-ci/flake-parts";
      inputs.nixpkgs-lib.follows = "nixpkgs";
    };

    # HM modules follow the host stable channel.
    home-manager = {
      url = "github:nix-community/home-manager/release-26.11";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # Daily-updated packages for AI coding agents: dsh, herdr, antigravity
    # and the review/usage tooling around them. Grok was removed and zcode is
    # deliberately not installed (see aspects/dev/ai-agents/README.md).
    # Deliberately NOT `follows`-ed: upstream only builds and caches against its own pinned
    # nixpkgs-unstable, and pointing it at this flake's stable `nixpkgs` would
    # both break eventually and miss every prebuilt binary. The cost is one
    # extra nixpkgs evaluation; the payoff is cache.numtide.com hits, wired up
    # in aspects/system/maintenance/nix.nix.
    llm-agents.url = "github:numtide/llm-agents.nix";

    # System module shares stable; it creates no independent host package set.
    sops-nix = {
      url = "github:Mic92/sops-nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # Weekly-updated prebuilt nix-index database, so we never run `nix-index`
    # manually. Provides the command-not-found handler + `nix-locate` + comma.
    # Database module follows stable for the existing package/module interface.
    nix-index-database = {
      url = "github:nix-community/nix-index-database";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # Noctalia's file manager. The flake's package recipe is pure source; it
    # follows this repository's nixpkgs so the binary links the same glibc,
    # Mesa/EGL and GTK stack as the rest of the host. Only the source tree is
    # taken from upstream (pinned tag, no separate nixpkgs evaluation).
    luciole = {
      url = "github:noctalia-dev/luciole/v1.1.0";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # Formatter tooling follows stable; no separate package instance.
    treefmt-nix = {
      url = "github:numtide/treefmt-nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = inputs: inputs.flake-parts.lib.mkFlake { inherit inputs; } ./nix;
}
