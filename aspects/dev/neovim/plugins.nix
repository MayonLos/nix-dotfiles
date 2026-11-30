{ pkgs }:

let
  inherit (pkgs) vimPlugins;
  inherit (pkgs) lib;

  # Single source for the configured plugin inventory. Each entry names the
  # nixpkgs attribute (for upgrades), the payload derivation, the Lua pack
  # directory name that lz.n packadds, the owning `mayon.plugins.*` domain and
  # the loading stage:
  #   startup  - wrapper preloads before VIMINIT; exactly lz.n/onedark/snacks
  #   eager    - lz.n spec loads on an event (T1/T3), no user action needed
  #   lazy     - lz.n spec loads on keys/cmd/ft (T2)
  #   explicit - no lz.n spec; feature/UI code calls loader.pack("name")
  # `dependencyMap`, `manifest` and `startupNames` are derived from this list,
  # so adding a root cannot silently miss the Lua spec or the pack inventory.
  entries = [
    {
      attr = "lz-n";
      pkg = vimPlugins.lz-n;
      group = "core";
      stage = "startup";
    }
    {
      attr = "oil-nvim";
      pkg = vimPlugins.oil-nvim;
      group = "navigation";
      stage = "lazy";
    }
    {
      attr = "yazi-nvim";
      pkg = vimPlugins.yazi-nvim;
      group = "navigation";
      stage = "lazy";
    }
    {
      attr = "todo-comments-nvim";
      pkg = vimPlugins.todo-comments-nvim;
      group = "utility";
      stage = "eager";
    }
    {
      attr = "rainbow-delimiters-nvim";
      pkg = vimPlugins.rainbow-delimiters-nvim.overrideAttrs (old: {
        # Upstream 0.12 health returns before its default-config report, so 0.12
        # treats a valid Lua setup as an empty/error health report.
        postPatch = (old.postPatch or "") + ''
          substituteInPlace lua/rainbow-delimiters/health.lua \
            --replace-fail 'function M.check()' 'function M.check() start("Rainbow delimiters"); ok("Plugin loaded; default or Lua setup is supported")'
        '';
      });
      group = "decorations";
      stage = "eager";
    }
    {
      attr = "nvim-highlight-colors";
      pkg = vimPlugins.nvim-highlight-colors;
      group = "decorations";
      stage = "eager";
    }
    {
      attr = "tiny-glimmer-nvim";
      pkg = vimPlugins.tiny-glimmer-nvim;
      group = "decorations";
      stage = "eager";
    }
    {
      attr = "tiny-inline-diagnostic-nvim";
      pkg = vimPlugins.tiny-inline-diagnostic-nvim;
      group = "decorations";
      stage = "eager";
    }
    {
      attr = "codecompanion-nvim";
      # unstable: stable 19.13 lacks the ACP fix; the current unstable 20.2.0
      # has been checked against the interactions/inline/ACP API.
      pkg = pkgs.unstable.codecompanion-nvim.overrideAttrs (_: {
        # Keep the runtime graph on the editor's stable LuaJIT/Plenary. Mixing
        # unstable Plenary would introduce a second LuaJIT into the wrapper env.
        dependencies = [ vimPlugins.plenary-nvim ];
      });
      group = "ai";
      stage = "lazy";
    }
    {
      attr = "minuet-ai-nvim";
      pkg = vimPlugins.minuet-ai-nvim;
      group = "ai";
      stage = "lazy";
    }
    {
      attr = "mini-diff";
      pkg = vimPlugins.mini-diff;
      group = "ai";
      stage = "explicit";
    }
    {
      attr = "mini-sessions";
      pkg = vimPlugins.mini-sessions;
      group = "utility";
      stage = "explicit";
    }
    {
      attr = "mini-ai";
      pkg = vimPlugins.mini-ai;
      group = "editing";
      stage = "explicit";
    }
    {
      attr = "dial-nvim";
      pkg = vimPlugins.dial-nvim;
      group = "editing";
      stage = "lazy";
    }
    {
      attr = "edgy-nvim";
      pkg = vimPlugins.edgy-nvim;
      group = "layout";
      stage = "eager";
    }
    {
      attr = "smart-splits-nvim";
      pkg = vimPlugins.smart-splits-nvim;
      group = "layout";
      stage = "eager";
    }
    {
      attr = "codecompanion-history-nvim";
      pkg = vimPlugins.codecompanion-history-nvim.overrideAttrs (_: {
        dependencies = [ vimPlugins.plenary-nvim ];
        doCheck = false;
      });
      group = "ai";
      stage = "explicit";
    }
    {
      attr = "conform-nvim";
      pkg = vimPlugins.conform-nvim;
      group = "formatting";
      stage = "eager";
    }
    {
      attr = "codediff-nvim";
      pkg = vimPlugins.codediff-nvim;
      group = "git";
      stage = "lazy";
    }
    {
      attr = "flash-nvim";
      pkg = vimPlugins.flash-nvim;
      group = "editing";
      stage = "eager";
    }
    {
      attr = "gitsigns-nvim";
      pkg = vimPlugins.gitsigns-nvim;
      group = "git";
      stage = "eager";
    }
    {
      attr = "grug-far-nvim";
      pkg = vimPlugins.grug-far-nvim;
      group = "utility";
      stage = "lazy";
    }
    {
      attr = "heirline-nvim";
      pkg = vimPlugins.heirline-nvim;
      group = "layout";
      stage = "explicit";
    }
    {
      attr = "lazydev-nvim";
      pkg = vimPlugins.lazydev-nvim;
      group = "lua";
      stage = "lazy";
    }
    {
      attr = "nvim-lint";
      pkg = vimPlugins.nvim-lint;
      group = "lint";
      stage = "eager";
    }
    {
      attr = "nvim-dap";
      pkg = vimPlugins.nvim-dap;
      group = "utility";
      stage = "lazy";
    }
    {
      attr = "nvim-dap-view";
      pkg = vimPlugins.nvim-dap-view;
      group = "utility";
      stage = "explicit";
    }
    {
      attr = "nvim-dap-virtual-text";
      pkg = vimPlugins.nvim-dap-virtual-text;
      group = "utility";
      stage = "explicit";
    }
    {
      attr = "one-small-step-for-vimkind";
      pkg = vimPlugins.one-small-step-for-vimkind;
      group = "utility";
      stage = "explicit";
    }
    {
      attr = "nvim-jdtls";
      pkg = vimPlugins.nvim-jdtls;
      group = "languages";
      stage = "explicit";
    }
    {
      attr = "aerial-nvim";
      pkg = vimPlugins.aerial-nvim;
      group = "layout";
      stage = "eager";
    }
    {
      attr = "neogit";
      pkg = vimPlugins.neogit;
      group = "git";
      stage = "lazy";
    }
    {
      attr = "nvim-autopairs";
      pkg = vimPlugins.nvim-autopairs;
      group = "editing";
      stage = "eager";
    }
    {
      attr = "multicursor-nvim";
      pkg = vimPlugins.multicursor-nvim;
      group = "editing";
      stage = "explicit";
    }
    {
      attr = "nvim-surround";
      pkg = vimPlugins.nvim-surround;
      group = "editing";
      stage = "explicit";
    }
    {
      attr = "nvim-treesitter-context";
      pkg = vimPlugins.nvim-treesitter-context;
      group = "editing";
      stage = "explicit";
    }
    {
      attr = "nvim-treesitter-textobjects";
      pkg = vimPlugins.nvim-treesitter-textobjects;
      group = "editing";
      stage = "explicit";
    }
    {
      attr = "nvim-web-devicons";
      pkg = vimPlugins.nvim-web-devicons;
      group = "decorations";
      stage = "eager";
    }
    {
      attr = "onedark-nvim";
      pkg = vimPlugins.onedark-nvim;
      group = "core";
      stage = "startup";
    }
    {
      attr = "render-markdown-nvim";
      pkg = vimPlugins.render-markdown-nvim;
      group = "markdown";
      stage = "lazy";
    }
    {
      attr = "img-clip-nvim";
      pkg = vimPlugins.img-clip-nvim;
      group = "markdown";
      stage = "lazy";
    }
    {
      attr = "vim-table-mode";
      pkg = vimPlugins.vim-table-mode;
      group = "markdown";
      stage = "lazy";
    }
    {
      attr = "snacks-nvim";
      pkg = vimPlugins.snacks-nvim.overrideAttrs (old: {
        # LSP responses must enter the finder coroutine before its time-budget yield.
        patches = (old.patches or [ ]) ++ [ ./patches/snacks-lsp-coroutine.patch ];
        # Pinned 2.31 checks mmdc unconditionally. Make the disabled capability
        # explicit in rendering and health rather than installing Chromium/mmdc.
        postPatch = (old.postPatch or "") + ''
          # The pinned nvim-treesitter has no norg grammar. Disable only that
          # unsupported document-image integration; M.langs() discovers queries.
          test -f queries/norg/images.scm
          rm queries/norg/images.scm
          substituteInPlace lua/snacks/image/init.lua \
            --replace-fail 'if Snacks.health.have_tool("mmdc") then' 'if M.config.mermaid and M.config.mermaid.enabled == false then Snacks.health.info("Mermaid rendering disabled by configuration") elseif Snacks.health.have_tool("mmdc") then'
          substituteInPlace lua/snacks/image/doc.lua \
            --replace-fail 'if not Snacks.image.config.math.enabled and img.type == "math" then' 'if (img.type == "chart" and Snacks.image.config.mermaid and Snacks.image.config.mermaid.enabled == false) or (not Snacks.image.config.math.enabled and img.type == "math") then'
          # A resize may already be queued when the narrow layout closes a picker.
          # The closed picker releases preview/layout; skip its stale callback.
          substituteInPlace lua/snacks/picker/core/picker.lua \
            --replace-fail '      self:set_layout(Snacks.picker.config.layout(self.opts))' '      if not self.closed then self:set_layout(Snacks.picker.config.layout(self.opts)) end'
          # The finder can finish after close replaced its task with Async.nop().
          # Do not resume a matcher that has already been released.
          substituteInPlace lua/snacks/picker/core/finder.lua \
            --replace-fail '    finder(function(item)' '    finder(function(item) if picker.closed then return end' \
            --replace-fail '    if not self.task:aborted() then' '    if not self.task:aborted() and not picker.closed then'
          # A queued resize can still reach a list after close released its picker.
          substituteInPlace lua/snacks/picker/core/list.lua \
            --replace-fail 'function M:render()' 'function M:render() if not self.picker or self.picker.closed then return end' \
            --replace-fail 'function M:update_cursorline()' 'function M:update_cursorline() if not self.picker or self.picker.closed then return end'
          substituteInPlace lua/snacks/dashboard.lua \
            --replace-fail 'if M.status.did_setup then' 'if not M.status.did_setup then M.setup() end; if M.status.did_setup then'
        '';
      });
      group = "snacks";
      stage = "startup";
    }
    {
      attr = "trouble-nvim";
      pkg = vimPlugins.trouble-nvim;
      group = "languages";
      stage = "lazy";
    }
    {
      attr = "which-key-nvim";
      pkg = vimPlugins.which-key-nvim;
      group = "utility";
      stage = "eager";
    }
  ];

  configuredPlugins = map (entry: entry.pkg) entries;

  parsers = import ./parsers.nix { inherit pkgs; };
  configured = configuredPlugins ++ [ parsers.plugin ];
  # The LSP setup uses Nixpkgs' pinned nvim-lspconfig server definitions.
  # Server definitions are a runtime dependency of the language contribution
  # consumer, independent of the visual plugins above.
  runtimeDependencies = [ vimPlugins.nvim-lspconfig ];
  roots = configured ++ runtimeDependencies;

  # Nixpkgs stores Vim plugin runtime dependencies in passthru.dependencies.
  # Walk that graph explicitly so every plugin and parser/query dependency is
  # present once in the wrapped package's package directory.
  visit =
    seen: pending:
    if pending == [ ] then
      seen
    else
      let
        current = builtins.head pending;
        rest = builtins.tail pending;
        path = current.outPath;
        # `withPlugins` changes nvim-treesitter's passthru dependency graph but
        # leaves its output path unchanged. Always traverse dependencies even
        # when the plugin payload is already present; only deduplicate payloads.
        nextSeen =
          if builtins.elem path (map (plugin: plugin.outPath) seen) then seen else seen ++ [ current ];
      in
      visit nextSeen ((current.dependencies or [ ]) ++ rest);

  closure = visit [ ] roots;
  # Parser/query payloads are served by the single parserRuntime buildEnv below
  # instead of being packadd'ed one by one. Walk the parser plugin's graph so
  # its transitive query payloads (html_tags, ecma, jsx, ...) are recognised
  # as parser resources as well, not just its direct dependencies.
  parserPayloads = visit [ ] parsers.plugin.dependencies;

  byName = plugin: lib.getName plugin;
  parserDuplicateNames = lib.concatMap (name: [
    "nvim-treesitter-grammar-${name}"
    "vimplugin-nvim-treesitter-queries-${name}"
  ]) parsers.runtimeProvided;
  # parserRuntime links the whole parser/query graph, including transitive
  # resources such as the typescript grammar pulled in by tsx. Names that the
  # Neovim runtime already provides are filtered out so the runtimepath entry
  # never shadows a builtin parser with a second copy.
  parserRuntimePaths = builtins.filter (
    plugin: !(lib.elem (byName plugin) parserDuplicateNames)
  ) parserPayloads;
  rootNames = map byName roots;
  parserPayloadNames = map byName parserPayloads;
  packableNames = builtins.filter (name: !(builtins.elem name parserPayloadNames)) (
    map byName closure
  );
  # The packable payload graph the Lua loader walks. Parser resources are
  # dropped on both sides: their parser/queries reach the editor through
  # parserRuntime, so nvim-treesitter's dependency list becomes empty instead
  # of triggering 76 packadds.
  dependencyMap = builtins.listToAttrs (
    map (
      plugin:
      let
        name = byName plugin;
      in
      {
        inherit name;
        value = builtins.filter (dep: !(builtins.elem dep parserPayloadNames)) (
          map byName (plugin.dependencies or [ ])
        );
      }
    ) (builtins.filter (plugin: builtins.elem (byName plugin) packableNames) closure)
  );
  startup =
    with vimPlugins;
    [
      lz-n
      onedark-nvim
    ]
    ++ builtins.filter (p: pkgs.lib.getName p == "snacks.nvim") configuredPlugins;
  startupNames = map byName startup;
  # List the complete closure explicitly as optional too: nixpkgs otherwise
  # promotes dependencies of optional roots into start/. Parser/query payloads
  # stay in the wrapper closure for Nix's dependency graph but are not packadd
  # targets; parserRuntime links their parser/queries resources.
  plugins = map (plugin: {
    inherit plugin;
    optional = !(builtins.elem plugin.outPath (map (p: p.outPath) startup));
  }) closure;

  manifest = map (entry: {
    inherit (entry) attr group stage;
    inherit (entry) pkg;
    lua = byName entry.pkg;
  }) entries;
  manifestData = map (record: {
    inherit (record) lua group stage;
  }) manifest;
  manifestByName = builtins.listToAttrs (
    map (record: {
      name = record.lua;
      value = {
        inherit (record) group stage;
      };
    }) manifest
  );
  # Automatic dependencies discovered by the closure walk (plenary, nui and
  # the parser/query payloads). Checks use the full list; the generated Lua
  # manifest only needs the packable subset for loader-name validation.
  implicit = builtins.filter (name: !(builtins.elem name rootNames)) (map byName closure);
  packableImplicit = builtins.filter (name: !(builtins.elem name parserPayloadNames)) implicit;
in
{
  inherit
    configured
    configuredPlugins
    dependencyMap
    entries
    implicit
    manifest
    manifestByName
    manifestData
    packableNames
    packableImplicit
    parserDuplicateNames
    parserPayloadNames
    parserRuntimePaths
    parsers
    plugins
    runtimeDependencies
    startup
    startupNames
    ;
  parserRuntime = [
    (pkgs.buildEnv {
      name = "nvim-parser-runtime";
      paths = parserRuntimePaths;
      pathsToLink = [
        "/parser"
        "/queries"
      ];
    }).outPath
  ];
}
