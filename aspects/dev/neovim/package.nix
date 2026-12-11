{
  pkgs,
  palette,
  contributions,
  nixOptions ? null,
  # full keeps the debug stack; minimal drops its tool closure and lets the
  # debug feature report the missing tools instead of failing (see README).
  profile ? "full",
  # Composed callers pass the CLI features' builds for tools they already
  # install (patched lazygit/tmux). The wrapper then shares those derivations
  # instead of adding a second, unpatched copy to the system closure. Standalone
  # factory calls keep the upstream package set defaults.
  tools ? { },
}:

let
  sourceConfig = ./config;
  # nixpkgs 26.11 froze Neovim at 0.12.7 before upstream released 0.13.0 on
  # 2026-12-09. A second nixpkgs instance is not allowed here, so reuse the
  # 26.11 recipe with the upstream tag; the cmake inputs and the
  # system_rplugin_manifest patch are unchanged in 0.13.0. The runtime checks
  # below exercise the resulting binary. Upstream's bundled functional tests
  # are skipped: they are heavy and do not cover this repository's config.
  neovimVersion = "0.13.0";
  editor = pkgs.neovim-unwrapped.overrideAttrs (_old: {
    version = neovimVersion;
    src = pkgs.fetchurl {
      url = "https://github.com/neovim/neovim/archive/refs/tags/v${neovimVersion}.tar.gz";
      hash = "sha256-HyyiTRKGthFADW24Pt9G2Y1nwKUvpn0Xkp1a80NuVeM=";
    };
    doCheck = false;
    # wrapNeovimUnstable in 26.11 reads the pre-0.13 desktop file name; 0.13
    # renamed it to the reverse-DNS ID. Keep a compatibility entry until the
    # nixpkgs wrapper catches up.
    postInstall = (_old.postInstall or "") + ''
      ln -s org.neovim.nvim.desktop $out/share/applications/nvim.desktop
    '';
  });
  languages = (import ../languages/contract.nix { inherit (pkgs) lib; }).collect contributions;
  debugTools = import ./debug-tools.nix { inherit pkgs profile; };
  pluginSet = import ./plugins.nix { inherit pkgs; };
  generated = import ./generated.nix {
    inherit
      pkgs
      palette
      nixOptions
      pluginSet
      ;
    languageData = languages;
    tools = debugTools.tools // {
      copilot = "${pkgs.copilot-language-server}/bin/copilot-language-server";
      sqlite3 = "${pkgs.lib.getLib pkgs.sqlite}/lib/libsqlite3.so";
    };
    versions = debugTools.versions // {
      codecompanion = pkgs.vimPlugins.codecompanion-nvim.version;
      copilot = pkgs.copilot-language-server.version;
      codediff = pkgs.vimPlugins.codediff-nvim.version;
    };
  };
  dataRuntime = generated.data;
  configPath = pkgs.runCommand "nvim-config" { } ''
    mkdir -p "$out"
    cp -R ${sourceConfig}/. "$out/"
    chmod -R u+w "$out"
    cp -R ${dataRuntime}/lua "$out/"
    # Resolve the pinned One Dark adapter once at build time, then ship LuaJIT
    # bytecode with this exact palette and editor. Dev configs fall back to the
    # live adapter; no user cache or runtime download is needed.
    export HOME="$TMPDIR/home"
    mkdir -p "$HOME"
    cat > "$TMPDIR/compile.lua" <<'LUA'
    vim.opt.runtimepath:prepend(vim.env.MAYON_THEME_PLUGIN)
    vim.opt.runtimepath:prepend(vim.env.MAYON_THEME_CONFIG)
    vim.g.mayon_compile_theme = true
    local original = vim.api.nvim_get_hl(0, {})
    require("mayon.ui.theme").setup()
    local highlights = {}
    for name, value in pairs(vim.api.nvim_get_hl(0, {})) do
      if not vim.deep_equal(value, original[name]) then highlights[name] = value end
    end
    local source = "return " .. vim.inspect(highlights)
    local chunk = assert(loadstring(source))
    local file = assert(io.open(vim.env.MAYON_THEME_CONFIG .. "/lua/mayon/generated_highlights.lua", "wb"))
    file:write(string.dump(chunk, true))
    file:close()
    LUA
    MAYON_THEME_PLUGIN=${pkgs.vimPlugins.onedark-nvim} MAYON_THEME_CONFIG="$out" \
      ${editor}/bin/nvim --headless -u NONE -i NONE -n \
      -c "luafile $TMPDIR/compile.lua" -c 'qa!'
    test -s "$out/lua/mayon/generated_highlights.lua"

  '';
  # PATH tools are part of the editor contract: keep one entry per actual
  # runtime consumer (see the feature README "PATH tools" table). nodejs and
  # lsof were removed in P3 -- packaged language servers bundle their own Node
  # runtime and nothing spawns `lsof`. The sqlite CLI stays: CodeCompanion's
  # health probe reports it when absent (it reads Copilot tokens from the
  # database) and that WARNING is not worth accepting as the permanent baseline.
  toolPackages = {
    lazygit = tools.lazygit or pkgs.lazygit;
    tmux = tools.tmux or pkgs.tmux;
  };
  editorTools = with pkgs; [
    file # CodeCompanion attachment MIME detection
    curl # CodeCompanion/minuet HTTP transport and nvim-treesitter health
    tree-sitter # nvim-treesitter health requirement (no install API is exposed)
    fd # Snacks picker file/explorer source
    ripgrep # Snacks grep, :Urls and project text search
    toolPackages.lazygit # <leader>gg through Snacks.lazygit
    yazi # yazi.nvim file manager
    trash-cli # fileops rename/delete trash path
    toolPackages.tmux # smart-splits multiplexer integration
    procps # nvim-dap process picker (ps)
    wl-clipboard # Wayland clipboard provider and img-clip paste
    sqlite # CodeCompanion health-probed optional Copilot token reader
  ];

  mkNeovim =
    { development }:
    pkgs.wrapNeovimUnstable editor {
      extraName = if development then "-dev" else "";

      inherit (pluginSet) plugins;

      # Wrapper VIMINIT sources the same init.lua that Home Manager links at
      # ~/.config/nvim/init.lua. The config tree itself owns global idempotence
      # for callers that reach it through another Neovim entry point.
      luaRcContent = ''
        local config_dir = vim.env.NVIM_CONFIG_DIR or "${configPath}"
        vim.opt.runtimepath:prepend("${dataRuntime}")
        vim.opt.runtimepath:append(${pkgs.lib.generators.toLua { } pluginSet.parserRuntime})
        vim.opt.runtimepath:prepend(config_dir)
        vim.opt.runtimepath:append(config_dir .. "/after")
        dofile(config_dir .. "/init.lua")
      '';

      withRuby = false;
      withPython3 = false;
      withNodeJs = false;
      withPerl = false;

      wrapperArgs =
        (
          if development then
            [
              "--set-default"
              "NVIM_CONFIG_DIR"
              configPath
            ]
          else
            [
              "--set"
              "NVIM_CONFIG_DIR"
              configPath
            ]
        )
        ++ [
          # 0.12/0.13 probe OSC 11 + DSR before --cmd/user config and block the
          # first frame. This editor fixes dark/truecolor explicitly and owns
          # a non-blocking OSC 11 lifecycle, so the native probe is redundant.
          "--set-default"
          "NVIM_NOTTYFAST"
          "1"
          "--prefix"
          "PATH"
          ":"
          (pkgs.lib.makeBinPath editorTools)
        ];
    };
in
{
  configDir = configPath;
  normal = mkNeovim { development = false; };
  dev = mkNeovim { development = true; };
}
