{ pkgs }:

let
  inherit (pkgs) lib;
  # Neovim 0.12.6 bundles parsers (lib/nvim/parser) and queries for c, lua,
  # markdown, markdown_inline and query. Packing those grammars again duplicates
  # the runtimepath entry without adding coverage (plan §2.3; `:checkhealth
  # nvim-treesitter` reported both copies). The remaining grammars are the
  # editor's actual language surface; vim/vimdoc stay because the plan keeps
  # its P3 regression window for them.
  runtimeProvided = [
    "c"
    "lua"
    "markdown"
    "markdown_inline"
    "query"
  ];
  grammarNames = [
    "cpp"
    "cuda"
    "python"
    "nix"
    "luadoc"
    "vim"
    "vimdoc"
    "html"
    "bash"
    "make"
    "cmake"
    "java"
    "matlab"
    "latex"
    "bibtex"
    "yaml"
    "json"
    "toml"
    "rust"
    "go"
    "gomod"
    "gosum"
    "kdl"
    "gitcommit"
    "diff"
    "regex"
    "css"
    "javascript"
    "scss"
    "svelte"
    "tsx"
    "typst"
    "vue"
  ];

  treesitter = pkgs.vimPlugins.nvim-treesitter;
  grammars = map (name: treesitter.builtGrammars.${name}) grammarNames;

  # The stable nixpkgs override turns each selected grammar into a plugin,
  # adds its declared parser dependencies, and includes its associated query
  # resources as dependency plugins. Keep that pinned package implementation.
  plugin = treesitter.withPlugins (_: grammars);
  queryNames = builtins.filter (name: builtins.hasAttr name treesitter.queries) grammarNames;
  queries = map (name: treesitter.queries.${name}) queryNames;
in
assert lib.assertMsg (lib.all (
  name: !(builtins.elem name runtimeProvided)
) grammarNames) "parsers.nix packs a grammar that Neovim's runtime already provides";
{
  inherit
    grammarNames
    grammars
    plugin
    queries
    runtimeProvided
    ;
}
