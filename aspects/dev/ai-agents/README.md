# AI agents

Installs selected command-line AI coding agents and a dedicated DeepSeek Harness desktop launcher. Inputs are the locked third-party package aliases and the user's interactive authentication at first launch; no API keys or login material are stored in Nix configuration.

Outputs include the DeepSeek Harness CLI/window launcher and Google Antigravity (`antigravity` desktop, `agy` CLI). Grok Build and Grok Bot were removed on 2026-12-02; their user data is preserved. Claude Code and its ACP adapter are not installed. The Harness desktop profile and runtime are kept under XDG data paths and isolated from legacy `~/.dsh` plugins. This feature does not start agents as services or run them automatically.

Owned files are `default.nix`, `ai-agents.nix`, and `dsh-desktop.nix`; all Nix files are private. Removing the feature removes package and desktop declarations but preserves agent histories, authentication, project files, harness state, and local models/data.
