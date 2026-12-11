{
  pkgs,
  appearance,
  home,
  ...
}:
let
  inherit (pkgs) lib;
  contributions =
    builtins.attrValues
      (import ../languages/contract.nix { inherit (pkgs) lib; }).defaults;
  neovim = import ./package.nix {
    inherit pkgs contributions;
    palette = appearance;
  };
  reduced = import ./package.nix {
    inherit pkgs contributions;
    palette = appearance // {
      reducedMotion = true;
    };
  };
  # Minimal profile: same config and plugin inventory, no debug tool closure.
  minimal = import ./package.nix {
    inherit pkgs contributions;
    palette = appearance;
    profile = "minimal";
  };
  plugins = import ./plugins.nix { inherit pkgs; };

  inherit (neovim) configDir;
  minimalConfigDir = minimal.configDir;
  normalNvim = "${neovim.normal}/bin/nvim";
  devNvim = "${neovim.dev}/bin/nvim";
  reducedNvim = "${reduced.normal}/bin/nvim";
  minimalNvim = "${minimal.normal}/bin/nvim";
  jqBin = "${pkgs.jq}/bin/jq";

  # Every domain check runs the same pinned servers/tools with the same private
  # HOME/XDG layout. Only the test list and fixtures differ, so a domain failure
  # is attributable to its own tests. Shared build inputs are deduplicated in
  # the store; each check stays independently addressable.
  nativeInputs = with pkgs; [
    git
    lua-language-server
    vscode-langservers-extracted
    stylua
    clang-tools
    basedpyright
    taplo
    marksman
    nixd
    nixfmt
    texlab
    texliveFull
    ruff
    typescript-language-server
    yaml-language-server
    bash-language-server
    cmake-language-server
    shfmt
    shellcheck
    cmake
    lua54Packages.luacheck
    pkgs.jq
  ];

  environment = ''
    # Every check gets a private HOME/XDG tree so headless runs never read or
    # write the user's editor state, and no check depends on another one's files.
    # All checks therefore remain independently buildable and rerunnable.
    export HOME="$TMPDIR/home"
    mkdir -p "$HOME"
    export XDG_CONFIG_HOME="$TMPDIR/config"
    export XDG_DATA_HOME="$TMPDIR/data"
    export XDG_STATE_HOME="$TMPDIR/state"
    export XDG_CACHE_HOME="$TMPDIR/cache"
    export NVIM_APPNAME=nvim
    unset VIMINIT
    mkdir -p "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_STATE_HOME" "$XDG_CACHE_HOME"
  '';

  testPath = test: "${configDir}/tests/${test}.lua";
  offlineFixture = "--cmd 'luafile ${configDir}/tests/selfcheck_offline.lua'";
  errorObserver = "--cmd 'luafile ${configDir}/tests/selfcheck_capture.lua'";

  # Run one test file in a fresh process with the offline Copilot transport.
  runTest = test: ''
    NVIM_TEST_FILE="${testPath test}" ${normalNvim} --headless ${offlineFixture} \
      -c 'luafile ${configDir}/tests/run.lua'
  '';

  # Run a test with the before-VIMINIT observer, then inspect its JSON report.
  # ERROR-level observations (notifications, echoes, callbacks, LSP stderr) fail.
  runObserved = test: ''
    NVIM_TEST_FILE="${testPath test}" ${normalNvim} --headless \
      ${errorObserver} ${offlineFixture} -c 'luafile ${configDir}/tests/run.lua'
    ${jqBin} -e '[.events[] | select(.level >= 4)] | length == 0' "$XDG_STATE_HOME/nvim/selfcheck.json"
  '';

  runAll = runner: tests: lib.concatMapStringsSep "\n" runner tests;

  # The single source of test ownership. Generated coverage (consumed by
  # tests/manifest.lua) and the domain scripts are derived from this map, so a
  # test cannot be dropped from every check without failing neovim-manifest.
  domainTests = {
    core = [
      "selfcheck_failure"
      "selfcheck_startup"
      "selfcheck_log"
      "selfcheck"
      "selfcheck_actions"
      "startup_inventory"
      "wrapper"
      "keymap_discovery"
    ];
    editing = [
      "overhaul"
      "fileops"
      "text_editing"
      "multicursor"
      "markdown_writing"
      "save_hooks"
      "lua_workspace"
      "embedded"
      "session_tools"
    ];
    completion = [
      "completion"
      "completion_ui"
      "native"
      "integration"
      "ai"
    ];
    ui = [
      "startup"
      "interface"
      "panels_picker"
      "panels_ai"
      "panels_aux"
      "panels_surface"
      "picker_lsp"
      "outline_race"
      "document_workbench"
      "modern"
      "refinement"
      "runtime_smoke"
    ];
    lsp = [
      "selfcheck_languages"
      "samples"
      "document_startup"
      "lsp"
      "lsp_contract"
    ];
    integrations = [
      "codediff"
      "workflow"
      "debug"
      "debug_gdb"
      "java_debug"
    ];
  };
  # health.lua and selfcheck_health.lua run in neovim-health with bespoke
  # assertions, so they are not part of a generic domain script.
  healthTests = [
    "health"
    "selfcheck_health"
  ];
  # Infra checks with bespoke runners: the minimal-profile contract, keymap
  # snapshot/docs and theme palette contract each own a single test file.
  minimalTests = [ "minimal" ];
  keymapTests = [ "keymap_export" ];
  themeTests = [ "theme_contract" ];
  allReferencedTests = lib.unique (
    lib.flatten (lib.attrValues domainTests) ++ healthTests ++ minimalTests ++ keymapTests ++ themeTests
  );
  coverageFile = pkgs.writeText "neovim-test-coverage.txt" (
    lib.concatMapStrings (test: "${test}.lua\n") allReferencedTests
  );

  mkDomainCheck =
    name: body:
    let
      tests = domainTests.${name};
    in
    pkgs.runCommand "neovim-${name}-check"
      {
        nativeBuildInputs = nativeInputs;
      }
      ''
        ${environment}
        ${body}
        printf 'neovim-${name}: %s\n' "${lib.concatStringsSep " " tests}" > "$out"
      '';

  # Domain scripts. Each domain is one derivation, so a failure can be rerun with
  # a single `nix build .#checks.x86_64-linux.neovim-<domain>`.
  coreCheck = mkDomainCheck "core" ''
    # Negative fixture: the observer must reject injected runtime errors.
    if NVIM_TEST_FILE="${testPath "selfcheck_failure"}" \
      ${normalNvim} --headless \
      ${errorObserver} \
      -c 'luafile ${configDir}/tests/run.lua' > "$TMPDIR/selfcheck-failure.log" 2>&1; then
      echo "selfcheck swallowed an injected runtime error"
      exit 1
    fi
    grep -q SELFCHECK_INJECTION_OBSERVED "$TMPDIR/selfcheck-failure.log"
    grep -q 'captured runtime ERROR' "$TMPDIR/selfcheck-failure.log"

    # Seven fresh-process startup paths: empty, file, directory, session
    # save/restore, stdin and help.
    mkdir -p "$TMPDIR/startup-project"
    printf 'int main(void) { return 0; }\n' > "$TMPDIR/startup-project/main.c"
    (
      cd "$TMPDIR/startup-project"
      for scenario in empty file directory session-save session-restore pipe help; do
        args=()
        case "$scenario" in
          file|session-save) args=(main.c) ;;
          directory) args=(.) ;;
          pipe) args=(-) ;;
          help) args=("+help help") ;;
        esac
        printf 'pipe fixture\n' | NVIM_STARTUP_CASE="$scenario" \
          NVIM_TEST_FILE="${testPath "selfcheck_startup"}" \
          ${normalNvim} --headless \
          ${errorObserver} \
          ${offlineFixture} \
          "''${args[@]}" -c 'luafile ${configDir}/tests/run.lua'
        ${jqBin} -e '[.events[] | select(.level >= 4)] | length == 0' "$XDG_STATE_HOME/nvim/selfcheck.json"
      done
    )

    # Observer paths for lazy setup and scheduled callbacks.
    ${runAll runObserved [
      "selfcheck_log"
      "selfcheck"
      "selfcheck_actions"
    ]}

    ${runAll runTest [ "keymap_discovery" ]}

    # Loading inventory: empty startup, first plain document and first Lua
    # document each run in a fresh process so the packadd graph is exact.
    for scenario in empty txt lua; do
      NVIM_STARTUP_INVENTORY="$scenario" NVIM_TEST_FILE="${testPath "startup_inventory"}" \
        ${normalNvim} --headless ${offlineFixture} -c 'luafile ${configDir}/tests/run.lua'
    done

    # Wrapper modes: normal, development override and reduced motion.
    NVIM_TEST_FILE="${testPath "wrapper"}" NVIM_CHECK_MODE=reduced ${reducedNvim} --headless \
      ${offlineFixture} -c 'luafile ${configDir}/tests/run.lua'
    NVIM_TEST_FILE="${testPath "wrapper"}" NVIM_CHECK_MODE=dev \
      NVIM_EXPECTED_CONFIG_DIR=${./config} NVIM_CONFIG_DIR=${./config} \
      ${devNvim} --headless ${offlineFixture} -c 'luafile ${configDir}/tests/run.lua'
    NVIM_TEST_FILE="${testPath "wrapper"}" NVIM_CHECK_MODE=normal NVIM_CONFIG_DIR=/invalid-config \
      ${normalNvim} --headless ${offlineFixture} -c 'luafile ${configDir}/tests/run.lua'

    # A failing assertion must exit nonzero; swallowing it is a check regression.
    echo 'error("expected failure")' > "$TMPDIR/failure.lua"
    if NVIM_TEST_FILE="$TMPDIR/failure.lua" ${normalNvim} --headless \
      ${offlineFixture} -c 'luafile ${configDir}/tests/run.lua' > "$TMPDIR/failure.log" 2>&1; then
      echo "failed assertion was swallowed"
      exit 1
    fi
  '';

  editingCheck = mkDomainCheck "editing" ''
    ${runAll runTest [
      "overhaul"
      "fileops"
      "text_editing"
      "multicursor"
      "markdown_writing"
      "save_hooks"
      "lua_workspace"
      "embedded"
    ]}
    ${runAll runObserved [ "session_tools" ]}
  '';

  completionCheck = mkDomainCheck "completion" ''
    ${runAll runTest [
      "completion"
      "completion_ui"
      "native"
      "integration"
      "ai"
    ]}
  '';

  uiCheck = mkDomainCheck "ui" ''
    ${runAll runTest [
      "startup"
      "interface"
      "panels_picker"
      "panels_ai"
      "panels_aux"
      "panels_surface"
      "picker_lsp"
      "document_workbench"
      "modern"
      "refinement"
      "runtime_smoke"
    ]}
    ${runAll runObserved [ "outline_race" ]}
  '';

  # The LSP domain also owns the P3 contract: no legacy lspconfig API, enabled
  # config inventory, native default-key audit and `:checkhealth vim.lsp`.
  lspCheck =
    pkgs.runCommand "neovim-lsp-check"
      {
        nativeBuildInputs = nativeInputs;
      }
      ''
        ${environment}

        # Server definitions come from generated language data through
        # vim.lsp.config/enable; the deprecated lspconfig module API is forbidden.
        if grep -RIn 'require("lspconfig")' ${./config} > "$TMPDIR/lspconfig-hits"; then
          cat "$TMPDIR/lspconfig-hits" >&2
          echo "legacy lspconfig API is forbidden" >&2
          exit 1
        fi

        # 13-filetype matrix with the observer and server log classification.
        for sample in tsx ts c h nix lua md py json yaml sh make cmake; do
          NVIM_SAMPLE="$sample" NVIM_TEST_FILE="${testPath "selfcheck_languages"}" \
            ${normalNvim} --headless ${errorObserver} ${offlineFixture} \
            -c 'luafile ${configDir}/tests/run.lua'
          ${jqBin} -e '[.events[] | select(.level >= 4)] | length == 0' "$XDG_STATE_HOME/nvim/selfcheck.json"
        done

        # Passing a file on argv is a different lazy-loading path from :edit.
        printf 'int main(void) { return 0; }\n' > "$TMPDIR/workbench-startup.c"
        NVIM_TEST_FILE="${testPath "document_startup"}" ${normalNvim} --headless \
          ${offlineFixture} "$TMPDIR/workbench-startup.c" -c 'luafile ${configDir}/tests/run.lua'

        # Real LSP attach samples: pinned servers come from nativeBuildInputs.
        for sample in lua cpp python toml markdown nix tex rust go; do
          NVIM_SAMPLE="$sample" NVIM_TEST_FILE="${testPath "samples"}" ${normalNvim} --headless \
            ${offlineFixture} -c 'luafile ${configDir}/tests/run.lua'
        done

        NVIM_LSP_INTEGRATION=1 ${runTest "lsp"}

        NVIM_LSP_AUDIT_REPORT="$TMPDIR/lsp-contract.json" \
          NVIM_TEST_FILE="${testPath "lsp_contract"}" ${normalNvim} --headless \
          ${offlineFixture} -c 'luafile ${configDir}/tests/run.lua'
        test -s "$TMPDIR/lsp-contract.json"

        {
          echo "neovim-lsp: ${lib.concatStringsSep " " domainTests.lsp}"
          cat "$TMPDIR/lsp-contract.json"
        } > "$out"
      '';

  integrationsCheck = mkDomainCheck "integrations" ''
    ${runAll runTest [
      "codediff"
      "workflow"
      "debug"
      "debug_gdb"
      "java_debug"
    ]}
  '';

  # Startup budget: same protocol script as manual runs. Loading native
  # completion on InsertEnter and starting the LSP graph only for a filetype
  # with a configured server brought the check-sandbox medians to
  # 9.90/32.29/44.74 ms (5 samples each; under parallel builds the same
  # protocol has measured 11.47/36.69/51.96 ms). Paired reruns against the
  # pre-change wrapper keep the same direction: empty -1..-3 ms, first .txt
  # -5..-11 ms, first .lua -1..-4 ms. The thresholds lock the improvement with
  # a noise margin for parallel domain builds: 14/55/75 ms; the three-attempt
  # loop absorbs one build burst while a real regression still fails.
  # The check PATH deliberately contains no LSP server: language-server spawn is
  # environment-owned and made the `.lua` sample fluctuate by tens of
  # milliseconds, while this budget guards editor-config startup regressions.
  startupBudgetCheck = pkgs.runCommand "neovim-startup-budget-check" { } ''
    ${environment}
    # Wall-clock startup time is inflated while Nix builds the other checks in
    # parallel on the same host. Run the fixed protocol up to three times and
    # accept the first passing run: one build burst cannot fail the budget, while
    # a real regression still fails every attempt. Thresholds never change.
    attempt=1
    while [ "$attempt" -le 3 ]; do
      if bash ${configDir}/tests/measure_startup.sh \
        --nvim ${normalNvim} \
        --runs 5 \
        --scenario empty,txt,lua \
        --threshold empty=14,txt=55,lua=75 \
        --json "$TMPDIR/startup-budget-$attempt.json"; then
        cp "$TMPDIR/startup-budget-$attempt.json" "$out"
        exit 0
      fi
      echo "startup budget attempt $attempt did not pass; retrying after the build burst" >&2
      attempt=$((attempt + 1))
      if [ "$attempt" -le 3 ]; then
        sleep 20
      fi
    done
    echo "startup budget failed in all 3 protocol runs" >&2
    exit 1
  '';

  # Manifest: Nix-side inventory assertions plus the Lua spec/payload closed
  # loop and test coverage report. The expected counts are the P2 inventory:
  # 44 configured plugin roots (manifest), 121 closure payloads (46 roots +
  # 73 parser/query resources + plenary/nui), 33 shipped grammars and zero
  # nvim-treesitter pack dependencies (parserRuntime replaces the 76 packadds).
  nixManifestData = {
    # The 44 configured roots plus the parser/query runtime plugin parsers.nix
    # contributes to the wrapper closure.
    configured = map lib.getName plugins.configured;
    manifest = map (record: {
      inherit (record)
        attr
        group
        lua
        stage
        ;
    }) plugins.manifest;
    # plugins.plugins entries are wrapNeovimUnstable's { plugin, optional }
    # attrs; the payload inventory name is the wrapped derivation's name.
    payloads = map (entry: lib.getName entry.plugin) plugins.plugins;
    runtime = map lib.getName plugins.runtimeDependencies;
    startup = plugins.startupNames;
    packable = plugins.packableNames;
    parserPayloads = plugins.parserPayloadNames;
    parserRuntimePayloads = map lib.getName plugins.parserRuntimePaths;
    inherit (plugins)
      dependencyMap
      implicit
      parserDuplicateNames
      ;
    grammars = plugins.parsers.grammarNames;
    queries = map lib.getName plugins.parsers.queries;
    runtimeProvidedGrammars = plugins.parsers.runtimeProvided;
    treesitterDependencies = plugins.dependencyMap."nvim-treesitter" or [ ];
  };
  nixManifestFile = pkgs.writeText "neovim-nix-manifest.json" (builtins.toJSON nixManifestData);

  configuredNames = nixManifestData.configured;
  manifestRecords = plugins.manifest;
  manifestNames = map (record: record.lua) manifestRecords;
  manifestStages = map (record: record.stage) manifestRecords;
  configuredPaths = map (plugin: plugin.outPath) plugins.configured;
  payloadPaths = map (entry: entry.plugin.outPath) plugins.plugins;
  startupNames = lib.sort (left: right: left < right) nixManifestData.startup;
  expectedStartup = [
    "lz.n"
    "onedark.nvim"
    "snacks.nvim"
  ];
  validStages = [
    "startup"
    "eager"
    "lazy"
    "explicit"
  ];
  # Domain module names from config/lua/mayon/plugins plus the startup core
  # bucket used by lz.n/onedark.
  validGroups = [
    "ai"
    "completion"
    "core"
    "decorations"
    "editing"
    "formatting"
    "git"
    "languages"
    "layout"
    "lint"
    "lua"
    "markdown"
    "navigation"
    "snacks"
    "treesitter"
    "utility"
  ];
  startupStageNames = lib.sort (left: right: left < right) (
    map (record: record.lua) (builtins.filter (record: record.stage == "startup") manifestRecords)
  );
  dependencyNames = lib.attrNames plugins.dependencyMap;
  nixAssertions = [
    {
      message = "configured plugin names are unique";
      ok = lib.length configuredNames == lib.length (lib.unique configuredNames);
    }
    {
      message = "configured plugin payloads are unique";
      ok = lib.length configuredPaths == lib.length (lib.unique configuredPaths);
    }
    {
      message = "every configured plugin is part of the payload closure";
      ok = lib.all (path: lib.elem path payloadPaths) configuredPaths;
    }
    {
      message = "the payload inventory contains no duplicate outPath";
      ok = lib.length payloadPaths == lib.length (lib.unique payloadPaths);
    }
    {
      message = "runtime data and configured plugins are disjoint";
      ok = lib.all (plugin: !(lib.elem plugin.outPath configuredPaths)) plugins.runtimeDependencies;
    }
    {
      message = "startup payloads are exactly lz.n, onedark.nvim and snacks.nvim";
      ok = startupNames == expectedStartup;
    }
    {
      message = "satellite-nvim stays removed from the plugin inventory";
      ok = !(lib.elem "satellite.nvim" configuredNames);
    }
    {
      # Deliberate inventory changes must update this number and the manifest
      # baseline together; re-adding dead roots then cannot slip through.
      # 44 hand-configured roots plus the merged parser/query runtime plugin.
      message = "configured plugin count is 45 (44 manifest roots + parser runtime)";
      ok = lib.length configuredNames == 45;
    }
    {
      message = "the manifest covers the 44 configured plugin roots";
      ok = lib.length manifestRecords == 44;
    }
    {
      message = "manifest pack names are unique and are configured payloads";
      ok =
        lib.length manifestNames == lib.length (lib.unique manifestNames)
        && lib.all (name: lib.elem name configuredNames) manifestNames;
    }
    {
      message = "every manifest entry keeps its nixpkgs attribute and Lua pack name";
      ok =
        lib.all (record: record.lua == lib.getName record.pkg) manifestRecords
        && lib.all (record: pkgs.vimPlugins ? ${record.attr}) manifestRecords;
    }
    {
      message = "manifest stages are startup/eager/lazy/explicit";
      ok = lib.all (stage: lib.elem stage validStages) manifestStages;
    }
    {
      message = "manifest groups are known plugin domains or core";
      ok = lib.all (record: lib.elem record.group validGroups) manifestRecords;
    }
    {
      message = "the manifest startup stage is exactly the three startup payloads";
      ok = startupStageNames == expectedStartup;
    }
    {
      message = "the payload inventory has 121 entries (46 roots + 73 parser resources + 2 implicit)";
      ok = lib.length nixManifestData.payloads == 121;
    }
    {
      message = "the packable payload map holds the 48 lz.n-addressable names";
      ok =
        lib.length dependencyNames == 48
        &&
          lib.sort (left: right: left < right) dependencyNames
          == lib.sort (left: right: left < right) nixManifestData.packable;
    }
    {
      message = "nvim-treesitter has no pack dependencies (parserRuntime provides parser/queries)";
      ok = nixManifestData.treesitterDependencies == [ ];
    }
    {
      message = "every pack dependency resolves to another packable payload";
      ok = lib.all (deps: lib.all (dep: lib.elem dep dependencyNames) deps) (
        builtins.attrValues plugins.dependencyMap
      );
    }
    {
      message = "all parser grammars are unique and exclude the runtime-provided set";
      ok =
        lib.length nixManifestData.grammars == lib.length (lib.unique nixManifestData.grammars)
        && lib.all (
          name: !(lib.elem name nixManifestData.runtimeProvidedGrammars)
        ) nixManifestData.grammars;
    }
    {
      message = "parser inventory is 73 payloads (33 grammars + 33 queries + 7 transitive resources)";
      ok = lib.length nixManifestData.parserPayloads == 73;
    }
    {
      message = "queries are unique and cover every shipped grammar";
      ok =
        lib.length nixManifestData.queries == lib.length (lib.unique nixManifestData.queries)
        && lib.length nixManifestData.queries == 33;
    }
    {
      message = "parserRuntime links 71 resources and excludes the runtime-provided parsers";
      ok =
        lib.length nixManifestData.parserRuntimePayloads == 71
        && lib.all (
          name: !(lib.elem name nixManifestData.parserDuplicateNames)
        ) nixManifestData.parserRuntimePayloads;
    }
  ];

  assertionScript = lib.concatMapStrings (assertion: ''
    ${
      if assertion.ok then
        ''echo "ok: ${assertion.message}"''
      else
        ''echo "FAIL: ${assertion.message}" >&2; exit 1''
    }
  '') nixAssertions;

  manifestCheck =
    pkgs.runCommand "neovim-manifest-check"
      {
        nativeBuildInputs = [ pkgs.jq ];
      }
      ''
        ${environment}
        ${assertionScript}

        NVIM_MANIFEST_COVERAGE="${coverageFile}" \
          NVIM_MANIFEST_REPORT="$TMPDIR/lua-manifest.json" \
          NVIM_TEST_FILE="${testPath "manifest"}" ${normalNvim} --headless \
          ${offlineFixture} -c 'luafile ${configDir}/tests/run.lua'

        ${jqBin} -s '{ nix: .[0], lua: .[1] }' ${nixManifestFile} "$TMPDIR/lua-manifest.json" > "$out"
      '';

  # Health: load all plugins, run :checkhealth, accept only the headless kitty
  # graphics ERROR, require the WARNING whitelist and write the health text to
  # $out. The observer run also fails on captured runtime ERRORs.
  healthCheck =
    pkgs.runCommand "neovim-health-check"
      {
        nativeBuildInputs = nativeInputs;
      }
      ''
        ${environment}
        # :checkhealth reports the locale only when it is not UTF-8. The sandbox has
        # no login session, so pin a UTF-8 ctype instead of accepting a false ERROR.
        export LANG=C.UTF-8
        export LC_CTYPE=C.UTF-8
        export NVIM_HEALTH_REPORT="$TMPDIR/health-observed.txt"
        NVIM_TEST_FILE="${testPath "selfcheck_health"}" ${normalNvim} --headless \
          ${errorObserver} ${offlineFixture} -c 'luafile ${configDir}/tests/run.lua'
        ${jqBin} -e '[.events[] | select(.level >= 4)] | length == 0' "$XDG_STATE_HOME/nvim/selfcheck.json"
        test -s "$NVIM_HEALTH_REPORT"

        export NVIM_HEALTH_REPORT="$TMPDIR/health.txt"
        NVIM_TEST_FILE="${testPath "health"}" ${normalNvim} --headless \
          ${offlineFixture} -c 'luafile ${configDir}/tests/run.lua'
        test -s "$NVIM_HEALTH_REPORT"
        cp "$NVIM_HEALTH_REPORT" "$out"
      '';

  # Minimal package profile: the debug tool closure is gone, while startup,
  # plugins, LSP and formatting keep working and debug actions explain the gap.
  minimalCheck =
    pkgs.runCommand "neovim-minimal-check"
      {
        nativeBuildInputs = [ pkgs.jq ];
      }
      ''
        ${environment}
        NVIM_TEST_FILE="${minimalConfigDir}/tests/wrapper.lua" NVIM_CHECK_MODE=minimal \
          ${minimalNvim} --headless ${offlineFixture} -c 'luafile ${minimalConfigDir}/tests/run.lua'
        NVIM_TEST_FILE="${minimalConfigDir}/tests/minimal.lua" ${minimalNvim} --headless \
          ${offlineFixture} -c 'luafile ${minimalConfigDir}/tests/run.lua'
        echo "neovim-minimal: wrapper mode and debug-unavailable contract passed" > "$out"
      '';

  # Keymap snapshot: the committed fixture is the regression gate; docs/keymap.md
  # leader tokens must resolve to real mappings or documented lazy owners.
  keymapCheck =
    pkgs.runCommand "neovim-keymap-check"
      {
        nativeBuildInputs = [ pkgs.jq ];
      }
      ''
        ${environment}
        NVIM_KEYMAP_FIXTURE="${configDir}/tests/fixtures/keymaps.json" \
        NVIM_KEYMAP_DOCS="${../../../docs/keymap.md}" \
        NVIM_KEYMAP_EXPORT="$TMPDIR/keymaps.json" \
        NVIM_TEST_FILE="${testPath "keymap_export"}" ${normalNvim} --headless \
          ${offlineFixture} -c 'luafile ${configDir}/tests/run.lua'
        test -s "$TMPDIR/keymaps.json"
        {
          echo "neovim-keymap: startup snapshot, docs coverage and deferred-owner audit passed"
          cat "$TMPDIR/keymaps.json"
        } > "$out"
      '';

  # Theme: palette-only editor surfaces, rounded frames, removed groups stay
  # removed; no literal colors in the Lua theme adapter.
  themeCheck =
    pkgs.runCommand "neovim-theme-check"
      {
        nativeBuildInputs = [ pkgs.jq ];
      }
      ''
        ${environment}
        if grep -RInE '#[0-9a-fA-F]{6}' ${./config}/lua/mayon/ui/theme; then
          echo "ui/theme must not contain literal colors; use generated.theme.palette" >&2
          exit 1
        fi
        NVIM_TEST_FILE="${testPath "theme_contract"}" ${normalNvim} --headless \
          ${offlineFixture} -c 'luafile ${configDir}/tests/run.lua'
        echo "neovim-theme: palette contract, rounded frames and no literal colors passed" > "$out"
      '';

  domainChecks = {
    core = coreCheck;
    editing = editingCheck;
    completion = completionCheck;
    ui = uiCheck;
    lsp = lspCheck;
    integrations = integrationsCheck;
  };
  infrastructureChecks = {
    startup-budget = startupBudgetCheck;
    manifest = manifestCheck;
    health = healthCheck;
    minimal = minimalCheck;
    keymap = keymapCheck;
    theme = themeCheck;
  };
  allChecks = domainChecks // infrastructureChecks;
in
# Dedupe contract from the README "PATH tools" section: the composed editor
# passes the CLI features' patched lazygit/tmux into the factory, so the system
# closure must not also carry the upstream packages. A fallback to either
# upstream build here means the wrapper would reintroduce a second copy.
assert home.programs.lazygit.package.outPath != pkgs.lazygit.outPath;
assert home.programs.tmux.package.outPath != pkgs.tmux.outPath;
# yazi is already single-source: keep that true if the shell ever patches it.
assert home.programs.yazi.package.outPath == pkgs.yazi.outPath;
lib.mapAttrs' (name: check: lib.nameValuePair "neovim-${name}" check) allChecks
// {
  # Keep the historical aggregate name: docs front matter and local commands
  # reference checks.neovim. It only depends on the split checks.
  neovim = pkgs.runCommand "neovim-checks" { } ''
    {
      echo "neovim aggregate: all domain and infrastructure checks built successfully"
      echo "test coverage: ${toString (lib.length allReferencedTests)} tests across ${toString (lib.length (lib.attrNames allChecks))} checks"
      ${lib.concatMapStringsSep "
" (
        name:
        let
          check = allChecks.${name};
        in
        ''echo "${name}: ${check}"''
      ) (lib.attrNames allChecks)}
    } > "$out"
  '';
}
