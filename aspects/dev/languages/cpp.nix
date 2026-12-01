{ den, ... }:
{
  # Host build tools shared by every C/C++ workflow. The embedded firmware
  # workbench declares the same tools, so one aspect keeps both features from
  # carrying a second copy of the declaration (and from drifting apart).
  den.aspects.cpp-build-tools.homeManager = { pkgs, ... }: {
    home.packages = with pkgs; [
      cmake
      ninja
      pkg-config
      gdb
    ];
  };

  den.aspects.cpp-support = {
    includes = [ den.aspects.cpp-build-tools ];
    homeManager = { pkgs, ... }: {
      imports = [ ./cpp-tools.nix ];
      home.packages = [ pkgs.llvmPackages.clang-tools ];
    };
    editorLanguages = [ (import ./cpp-data.nix) ];
  };
}
