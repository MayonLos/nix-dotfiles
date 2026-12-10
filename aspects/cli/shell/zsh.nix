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
        accent = "magenta";
        nix = "cyan";
      }
    else
      {
        directory = "bold ${palette.blue}";
        branch = palette.fg;
        foreground = palette.fg;
        inherit (palette) muted;
        warning = palette.yellow;
        error = palette.red;
        accent = palette.purple;
        nix = palette.cyan;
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
        label = "blue";
        prompt = "blue";
        pointer = "blue";
        marker = "blue";
        spinner = "cyan";
        header = "bright-black";
        info = "bright-black";
        separator = "bright-black";
        scrollbar = "bright-black";
        "preview-border" = "bright-black";
        "preview-label" = "blue";
      }
    else
      {
        fg = palette.brightFg;
        bg = "-1";
        gutter = "-1";
        "fg+" = palette.brightFg;
        # A quiet selection surface instead of reversing the entire row.
        "bg+" = palette.selection;
        hl = palette.blue;
        "hl+" = palette.blue;
        inherit (palette) border;
        label = palette.blue;
        prompt = palette.blue;
        pointer = palette.blue;
        marker = palette.blue;
        spinner = palette.cyan;
        header = palette.fg;
        info = palette.fg;
        separator = palette.border;
        scrollbar = palette.border;
        "preview-border" = palette.border;
        "preview-label" = palette.blue;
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
      '--height=~45%' '--border=rounded' '--border-label= completions ' '--layout=reverse' \
      '--padding=0' '--info=inline-right' '--separator=─' '--no-scrollbar' \
      '--gutter= ' '--prompt=❯ ' '--pointer=▌'
    zstyle ':fzf-tab:*' switch-group '[' ']'
    zstyle ':completion:*' menu no
    zstyle ':completion:*:descriptions' format '[%d]'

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
      autosuggestion = {
        enable = true;
      }
      // lib.optionalAttrs (palette != null) {
        # Keep the ghost text on the same muted role as comments.
        highlight = "fg=${palette.muted}";
      };
      syntaxHighlighting = {
        enable = true;
        package = compiledSyntaxHighlighting;
        # Bracket pairs colored by nesting depth; Home Manager always keeps the
        # main highlighter first.
        highlighters = [ "brackets" ];
      }
      // lib.optionalAttrs (palette != null) {
        # ZLE accepts 24-bit styles, so the truecolor One Dark roles apply
        # directly instead of losing detail through the 8 ANSI names.
        styles = {
          "unknown-token" = "fg=${palette.red},bold";
          "reserved-word" = "fg=${palette.purple}";
          alias = "fg=${palette.green}";
          "suffix-alias" = "fg=${palette.green}";
          "global-alias" = "fg=${palette.green}";
          builtin = "fg=${palette.cyan}";
          function = "fg=${palette.blue}";
          command = "fg=${palette.brightFg}";
          precommand = "fg=${palette.green}";
          commandseparator = "fg=${palette.muted}";
          autodirectory = "fg=${palette.blue},underline";
          path = "fg=${palette.blue}";
          globbing = "fg=${palette.cyan}";
          "history-expansion" = "fg=${palette.purple}";
          "single-hyphen-option" = "fg=${palette.orange}";
          "double-hyphen-option" = "fg=${palette.orange}";
          assign = "fg=${palette.fg}";
          comment = "fg=${palette.muted},italic";
          "single-quoted-argument" = "fg=${palette.green}";
          "double-quoted-argument" = "fg=${palette.green}";
          "dollar-quoted-argument" = "fg=${palette.orange}";
          "back-quoted-argument" = "fg=${palette.green}";
          "back-quoted-argument-delimiter" = "fg=${palette.purple}";
          "dollar-double-quoted-argument" = "fg=${palette.green}";
          "back-double-quoted-argument" = "fg=${palette.cyan}";
          "back-dollar-quoted-argument" = "fg=${palette.cyan}";
          "rc-quote" = "fg=${palette.cyan}";
          redirection = "fg=${palette.purple}";
          "process-substitution-delimiter" = "fg=${palette.purple}";
          "command-substitution-delimiter" = "fg=${palette.purple}";
          "bracket-error" = "fg=${palette.red},bold";
          "bracket-level-1" = "fg=${palette.blue},bold";
          "bracket-level-2" = "fg=${palette.green},bold";
          "bracket-level-3" = "fg=${palette.purple},bold";
          "bracket-level-4" = "fg=${palette.yellow},bold";
          "bracket-level-5" = "fg=${palette.cyan},bold";
          arg0 = "fg=${palette.cyan}";
        };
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
        # Two lines: context (root/host, clock, repository state, Nix shell)
        # stays on the first line, while the status marker and the prompt
        # character stay next to the cursor. Startup cost is per-prompt
        # rendering only; the integration itself remains precompiled.
        format = "\${custom.root}$hostname$time$directory$git_branch$git_status$git_state$nix_shell$line_break$status$character";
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
        # Only visible while rebasing, merging, cherry-picking or reverting, so
        # the state stays in context without costing space in normal use.
        git_state = {
          format = "[$state]($style) ";
          style = promptColors.accent;
        };
        # Nix shells and devenv are this repository's main workflow: show the
        # indicator and impure/pure state in the cyan role.
        nix_shell = {
          format = "via [$symbol$state]($style) ";
          symbol = "❄ ";
          style = promptColors.nix;
        };
        time = {
          disabled = false;
          format = "[$time]($style) ";
          time_format = "%H:%M";
          style = promptColors.muted;
        };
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
        line_break.disabled = false;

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
        "--height=~45%"
        "--layout=reverse"
        # A rounded frame with a label separates the finder from the shell
        # output; the same frame and palette are reused by fzf-tab below.
        "--border=rounded"
        "--border-label=' fzf '"
        "--padding=0"
        "--info=inline-right"
        "--separator='─'"
        "--scrollbar='▐'"
        "--pointer=▌"
        "--gutter=' '"
        "--prompt='❯ '"
        "--marker=✓"
      ];
      historyWidget.options = [
        "--prompt='History ❯ '"
        "--border-label=' history '"
      ];
      fileWidget.options = [
        "--prompt='Files ❯ '"
        "--border-label=' files '"
        "--preview='bat --color=always --style=plain -- {}'"
        "--preview-window=right,50%,border-rounded,hidden"
        "--preview-label=' preview '"
        "--bind=ctrl-/:toggle-preview"
      ];
      changeDirWidget.options = [
        "--prompt='Directories ❯ '"
        "--border-label=' directories '"
        "--preview='eza --color=always --icons --group-directories-first -- {}'"
        "--preview-window=right,50%,border-rounded,hidden"
        "--preview-label=' preview '"
        "--bind=ctrl-/:toggle-preview"
      ];
      # Hex colors make the selected state match the shared palette exactly;
      # without an appearance palette, retain terminal ANSI inheritance.
      colors = fzfPalette;
    };
  };
}
