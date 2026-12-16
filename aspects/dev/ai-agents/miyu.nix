{ pkgs }:
# Miyu publishes only prebuilt Linux bundles, not a Nix package. Pin the
# official release tarball and keep its internal layout: `miyu` locates
# `resources/` next to itself, and the TUI helper ships in the same directory.
pkgs.stdenvNoCC.mkDerivation (finalAttrs: {
  pname = "miyu";
  version = "2026.12.1";

  src = pkgs.fetchurl {
    url = "https://github.com/miyu-agent/miyu/releases/download/v${finalAttrs.version}/miyu-${finalAttrs.version}-linux-x86_64.tar.gz";
    hash = "sha256-nFIv2vlUSFsZ6VzjGogqGvUm/izBQbtrN7K8KmyjXHI=";
  };

  sourceRoot = "miyu-${finalAttrs.version}-linux-x86_64";

  nativeBuildInputs = [ pkgs.autoPatchelfHook ];
  buildInputs = [ pkgs.stdenv.cc.cc.lib ];

  installPhase = ''
    runHook preInstall
    mkdir -p "$out/lib/miyu" "$out/bin"
    cp -a . "$out/lib/miyu"
    # Upstream's home install links only the launcher; the bundle finds the TUI
    # and resources through its own directory.
    ln -s "$out/lib/miyu/miyu" "$out/bin/miyu"
    runHook postInstall
  '';

  meta = {
    description = "Miyu agent harness (terminal edition)";
    homepage = "https://github.com/miyu-agent/miyu";
    license = pkgs.lib.licenses.agpl3Plus;
    platforms = [ "x86_64-linux" ];
    mainProgram = "miyu";
  };
})
