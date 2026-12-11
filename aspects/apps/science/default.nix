_: {
  den.aspects.science = {
    homeManager = { pkgs, ... }: {
      home.packages = [ pkgs.octaveFull ];
    };
  };
}
