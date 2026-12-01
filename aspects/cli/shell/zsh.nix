{
  palette,
  secretExports ? [ ],
}:
{
  config,
  lib,
  pkgs,
  osConfig ? { },
  ...
}:

let
  secretDirectory =
    if secretExports == [ ] then
      ""
    else
      builtins.dirOf osConfig.sops.secrets.${(builtins.head secretExports).name}.path;
  commonSecretDirectory = builtins.all (
    entry: osConfig.sops.secrets.${entry.name}.path == "${secretDirectory}/${entry.name}"
  ) secretExports;
  secretInit = lib.mkIf (secretExports != [ ]) (
    lib.mkBefore (
      if commonSecretDirectory then
        ''
          for _s in ${
            lib.concatMapStringsSep " " (entry: "${entry.name}:${entry.variable}") secretExports
          }; do
            _file="${secretDirectory}/''${_s%%:*}"
            _var="''${_s##*:}"
            [ -r "$_file" ] && export "$_var=$(<"$_file")"
          done
          unset _s _file _var

        ''
      else
        lib.concatMapStrings (entry: ''
          _file=${lib.escapeShellArg osConfig.sops.secrets.${entry.name}.path}
          [ -r "$_file" ] && export "${entry.variable}=$(<"$_file")"
          unset _file
        '') secretExports
    )
  );
  promptColors =
    if palette == null then
      {
        directory = "bold blue";
        branch = "white";
        foreground = "white";
        muted = "bright-black";
        warning = "yellow";
        error = "red";
      }
    else
      {
        directory = "bold ${palette.blue}";
        branch = palette.fg;
        foreground = palette.fg;
        inherit (palette) muted;
        warning = palette.yellow;
        error = palette.red;
      };
  fzfPalette =
    if palette == null then
      {
        fg = "-1";
        bg = "-1";
        gutter = "-1";
        "fg+" = "-1";
        "bg+" = "-1";
        hl = "blue";
        "hl+" = "blue";
        border = "bright-black";
        prompt = "blue";
        pointer = "blue";
        marker = "blue";
        spinner = "cyan";
        header = "bright-black";
        info = "bright-black";
      }
    else
      {
        fg = palette.brightFg;
        bg = "-1";
        gutter = "-1";
        "fg+" = palette.brightFg;
        "bg+" = "-1";
        hl = palette.blue;
        "hl+" = palette.blue;
        inherit (palette) border;
        prompt = palette.blue;
        pointer = palette.blue;
        marker = palette.blue;
        spinner = palette.cyan;
        header = palette.fg;
        info = palette.fg;
      };
  zshInit = ''

    # zsh parses no comments at all in interactive shells unless this option is
    # set, so pasting a command block with an inline `#` note passed the note
    # to the command as extra arguments. Non-interactive zsh already parses
    # comments, so only the interactive prompt needs the fix.
    setopt interactive_comments

    # fzf-tab supplies its own height after FZF_DEFAULT_OPTS; override it in
    # fzf-flags (appended last), while sharing the terminal palette with fzf.
    zstyle ':fzf-tab:*' use-fzf-default-opts yes
    zstyle ':fzf-tab:*' fzf-flags \
      '--height=~40%' '--border=none' '--layout=reverse' \
      '--padding=0' '--info=inline-right' '--no-scrollbar' '--gutter= ' '--prompt=❯ ' '--pointer=▌'
    zstyle ':fzf-tab:*' switch-group '[' ']'
    zstyle ':completion:*' menu no
    zstyle ':completion:*:descriptions' format '[%d]'
    ${lib.optionalString (
      palette != null
    ) "export ZSH_AUTOSUGGEST_HIGHLIGHT_STYLE='fg=${palette.muted}'"}

    zmodload zsh/terminfo 2>/dev/null
    autoload -U up-line-or-beginning-search down-line-or-beginning-search
    zle -N up-line-or-beginning-search
    zle -N down-line-or-beginning-search
    # TERM entries without terminfo (dumb, unset TERM) give empty key
    # sequences; binding those fails noisily, so bind them only when known.
    if [[ -n "''${terminfo[kcuu1]}" ]]; then
      bindkey "''${terminfo[kcuu1]}" up-line-or-beginning-search
      bindkey "''${terminfo[kcud1]}" down-line-or-beginning-search
    fi
    bindkey "^[[A" up-line-or-beginning-search
    bindkey "^[[B" down-line-or-beginning-search
    bindkey "^[OA" up-line-or-beginning-search
    bindkey "^[OB" down-line-or-beginning-search

  '';

  # Home Manager renders each shell integration as `eval "$(tool init zsh)"`,
  # so every interactive start forks starship, zoxide, atuin, direnv and fzf
  # just to build a static script. Render those scripts once per tool build
  # and zcompile them; `source` then loads the compiled form instead.
  integrations =
    pkgs.runCommand "zsh-integrations"
      {
        nativeBuildInputs = [
          pkgs.zsh
          config.programs.starship.package
          config.programs.zoxide.package
          config.programs.atuin.package
          config.programs.direnv.package
          config.programs.fzf.package
        ];
      }
      ''
        export HOME="$TMPDIR/home"
        mkdir -p "$HOME" "$out"
        starship init zsh > "$out/starship.zsh"
        zoxide init zsh ${lib.escapeShellArgs config.programs.zoxide.options} > "$out/zoxide.zsh"
        atuin init zsh ${lib.escapeShellArgs config.programs.atuin.flags} > "$out/atuin.zsh"
        direnv hook zsh > "$out/direnv.zsh"
        fzf --zsh > "$out/fzf.zsh"
        for script in "$out"/*.zsh; do
          zsh -fc 'zcompile "$1"' zsh "$script"
        done
        for compiled in "$out"/*.zwc; do
          zsh -fc 'zcompile -t "$1" > /dev/null' zsh "$compiled"
        done
      '';

  # These packages are sourced on every interactive start, so compile the hot
  # files. The default packages are kept; only their script form changes.
  compiledSyntaxHighlighting =
    pkgs.runCommand "zsh-syntax-highlighting-compiled"
      {
        nativeBuildInputs = [ pkgs.zsh ];
      }
      ''
        mkdir -p "$out"
        cp -a ${pkgs.zsh-syntax-highlighting}/. "$out/"
        chmod -R u+w "$out"
        find "$out" -name '*.zsh' -exec zsh -fc 'zcompile "$1"' zsh {} \;
      '';

  compiledFzfTab =
    pkgs.runCommand "zsh-fzf-tab-compiled"
      {
        nativeBuildInputs = [ pkgs.zsh ];
      }
      ''
        mkdir -p "$out"
        cp -a ${pkgs.zsh-fzf-tab}/share/fzf-tab/. "$out/"
        chmod -R u+w "$out"
        find "$out" -name '*.zsh' -exec zsh -fc 'zcompile "$1"' zsh {} \;
      '';

  # compinit's security audit (compaudit) walks every fpath directory on each
  # interactive start; measured in this repo at ~22 ms of the ~70 ms start.
  # The dump is user-owned and only rebuilt here, so `-C` (load the dump, skip
  # the audit) is safe once the dump is fresh, and the audit only runs when a
  # profile or plugin directory that supplies completions is newer than the
  # dump. zcompile keeps the dump cheap to source.
  completionInit = ''
    autoload -Uz compinit
    zmodload -F zsh/stat b:zstat
    _hpc_dump="''${ZDOTDIR:-$HOME}/.zcompdump"
    _hpc_rebuild=0
    if [[ -f $_hpc_dump && ! -O $_hpc_dump ]]; then
      # A dump written by another account (e.g. `sudo zsh`) cannot pass the
      # audit and would make compinit prompt; rebuild it as this user.
      _hpc_rebuild=1
    elif [[ -f $_hpc_dump ]]; then
      # Profile and plugin directories are symlinks whose own mtime moves when
      # an activation retargets them; `-nt` follows to the store path (mtime 1
      # there), so compare link mtimes with zstat -L.
      zstat -A _hpc_dump_time +mtime -- $_hpc_dump 2>/dev/null || _hpc_dump_time=(0)
      for _hpc_dir in ''${(z)NIX_PROFILES} $fpath; do
        zstat -LA _hpc_dir_time +mtime -- $_hpc_dir 2>/dev/null || continue
        (( _hpc_dir_time[1] > _hpc_dump_time[1] )) && { _hpc_rebuild=1; break }
      done
    else
      _hpc_rebuild=1
    fi
    if (( _hpc_rebuild )); then
      # Delete first: compinit reuses an existing dump whenever its file count
      # and zsh version still match, which would leave a dump retargeted
      # profiles made stale and send every later start down this slow path.
      command rm -f -- $_hpc_dump $_hpc_dump.zwc 2>/dev/null
      compinit
    else
      compinit -C
    fi
    if [[ -f $_hpc_dump && ( ! -f $_hpc_dump.zwc || $_hpc_dump -nt $_hpc_dump.zwc ) ]]; then
      zcompile -U -- $_hpc_dump 2>/dev/null
    fi
    unset _hpc_dump _hpc_rebuild _hpc_dir _hpc_dump_time _hpc_dir_time
  '';
in
{

  programs = {
    zsh = {
      enable = true;
      enableCompletion = true;
      autosuggestion.enable = true;
      syntaxHighlighting = {
        enable = true;
        package = compiledSyntaxHighlighting;
      };

      # One guarded compinit runs in this file (see completionInit in the let
      # block above); the NixOS-level /etc/zshrc compinit is disabled in
      # host.nix so the audit and dump are not duplicated.
      inherit completionInit;

      plugins = [
        {
          name = "fzf-tab";
          src = compiledFzfTab;
        }
      ];

      history = {
        size = 10000;
        save = 10000;
        ignoreDups = true;
        share = true;
      };

      shellAliases = {
        ls = "eza --icons=auto --group-directories-first";
        ll = "eza -l --icons=auto --git --group-directories-first --time-style=long-iso";
        la = "eza -la --icons=auto --git --group-directories-first --time-style=long-iso";
        # Home Manager already contributes a bare `lla`; defining it here keeps
        # every listing alias on the same icons, Git and long-ISO flags.
        lla = "eza -la --icons=auto --git --group-directories-first --time-style=long-iso";
        lt = "eza --tree --level=2 --icons=auto --group-directories-first";
        cat = "bat";
        ".." = "cd ..";
        "..." = "cd ../..";
        nr = "nh os switch";
        nc = "nh clean all --keep 5 --keep-since 14d --keep-one";
        lg = "lazygit";
        ff = "fastfetch";
        bt = "btop";
      };

      initContent = lib.mkMerge [
        secretInit
        zshInit
        # The integrations below replace Home Manager's `eval "$(tool init
        # zsh)"` blocks with the pre-rendered, zcompiled scripts. Keep the
        # same ordering marks so sourcing order (and therefore key bindings)
        # matches what Home Manager produces.
        (lib.mkOrder 851 "source ${integrations}/zoxide.zsh")
        (lib.mkOrder 910 ''
          if [[ $options[zle] = on ]]; then
            source ${integrations}/fzf.zsh
          fi
        '')
        (lib.mkOrder 1000 ''
          if [[ $TERM != "dumb" ]]; then
            source ${integrations}/starship.zsh
          fi
        '')
        (lib.mkOrder 1010 "source ${integrations}/direnv.zsh")
        (lib.mkOrder 1020 ''
          if [[ $options[zle] = on ]]; then
            source ${integrations}/atuin.zsh
          fi
        '')
      ];
    };

    starship = {
      enable = true;
      enableZshIntegration = false;
      settings = {
        add_newline = false;
        format = "\${custom.root}$hostname$directory$git_branch$git_status$status$character";
        right_format = "$cmd_duration";

        directory = {
          style = promptColors.directory;
          truncation_length = 3;
          truncation_symbol = "…/";
          truncate_to_repo = true;
        };
        git_branch.style = promptColors.branch;
        git_branch.format = "[ $branch]($style) ";
        git_status = {
          style = promptColors.foreground;
          format = "[($all_status$ahead_behind)]($style) ";
          stashed = "≡$count";
          modified = "~$count";
          staged = "+$count";
          untracked = "?$count";
          deleted = "×$count";
          renamed = "»$count";
          conflicted = "=$count";
        };
        cmd_duration = {
          min_time = 3000;
          format = "[· $duration]($style)";
          style = promptColors.muted;
        };
        nix_shell.disabled = true;
        python.disabled = true;
        nodejs.disabled = true;
        rust.disabled = true;
        golang.disabled = true;
        status = {
          disabled = false;
          symbol = "✘";
          style = promptColors.error;
          format = "[$symbol $status]($style) ";
        };
        character = {
          success_symbol = if palette == null then "[❯](blue)" else "[❯](${palette.blue})";
          error_symbol = if palette == null then "[❯](blue)" else "[❯](${palette.blue})";
        };
        sudo = {
          # Cached sudo credentials do not mean this shell is running as root.
          # The root-only custom module marks an actual root shell.
          disabled = true;
        };
        line_break.disabled = true;

        hostname = {
          ssh_only = true;
          style = if palette == null then "bold cyan" else "bold ${palette.cyan}";
          format = "@[$hostname]($style) ";
        };
        custom.root = {
          command = "${pkgs.coreutils}/bin/id -un";
          when = ''test "$(${pkgs.coreutils}/bin/id -u)" -eq 0'';
          style = promptColors.error;
          format = "[$output]($style) ";
        };
      };
    };

    zoxide = {
      enable = true;
      enableZshIntegration = false;
    };

    atuin = {
      enable = true;
      enableZshIntegration = false;
      flags = [ "--disable-up-arrow" ];
      settings = {
        auto_sync = false;
        update_check = false;
        style = "compact";
        inline_height = 20;
        enter_accept = false;
        filter_mode = "global";
        filter_mode_shell_up_key_binding = "session";
      }
      // lib.optionalAttrs (palette != null) {
        theme.name = "onedark";
      };
      themes = lib.optionalAttrs (palette != null) {
        onedark = {
          theme.name = "onedark";
          colors = {
            Base = palette.fg;
            AlertInfo = palette.green;
            AlertWarn = palette.yellow;
            AlertError = palette.red;
            Annotation = palette.fg;
            Guidance = palette.cyan;
            Important = palette.blue;
            Title = palette.brightFg;
            Muted = palette.fg;
          };
        };
      };
    };

    fzf = {
      enable = true;
      enableZshIntegration = false;
      defaultOptions = [
        "--height=~40%"
        "--layout=reverse"
        "--border=none"
        "--padding=0"
        "--info=inline-right"
        "--no-scrollbar"
        "--gutter=' '"
        "--prompt='❯ '"
        "--pointer=▌"
        "--marker=✓"
      ];
      historyWidgetOptions = [ "--prompt='History ❯ '" ];
      fileWidgetOptions = [
        "--prompt='Files ❯ '"
        "--preview='bat --color=always --style=plain -- {}'"
        "--preview-window=right,45%,border-left,hidden"
        "--bind=ctrl-/:toggle-preview"
      ];
      changeDirWidgetOptions = [
        "--prompt='Directories ❯ '"
        "--preview='eza --color=always --icons --group-directories-first -- {}'"
        "--preview-window=right,45%,border-left,hidden"
        "--bind=ctrl-/:toggle-preview"
      ];
      # Hex colors make the selected state match the shared palette exactly;
      # without an appearance palette, retain terminal ANSI inheritance.
      colors = fzfPalette;
    };
  };
}
