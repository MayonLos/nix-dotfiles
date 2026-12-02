# JetBrains IDEs

Installs IntelliJ IDEA and PyCharm for the selected user and routes shared native runtime support through `editing-runtime-host`. It reads the user `appearance` palette; the runtime aspect provides `nix-ld` libraries on the host.

The feature wraps each IDE to supply GLib’s `gsettings` on PATH and its desktop schemas on XDG_DATA_DIRS (the bundled JBR queries them while initializing the desktop theme). It exposes the libraries needed by the bundled Skiko renderer and disables only the overflow hint that was observed to cause a focus loop.

## Managed One Dark editor scheme

`resources/onedark.icls.in` is the option skeleton of the bundled `Islands Dark` editor scheme (IntelliJ Platform resource, Apache-2.0), with every colour replaced by an `@token@` placeholder. `scheme.nix` resolves those tokens from the shared `aspects/appearance/appearance/onedark.nix` palette and `lib/color-mix.nix` mixes only, and emits `OneDarkMayon.icls` (`scheme name="OneDarkMayon" version="142" parent_scheme="Darcula"`). It contains 71 global editor colours and 207 text attributes covering editor chrome, selection/caret/line numbers/gutter/indent guides, search and identifier highlights, errors/warnings/info, diff, run/debug console and log output, Markdown/HTML/XML/CSS/JS/Kotlin token attributes, plus the standard `DEFAULT_*` token keys. Anything not defined inherits from the bundled `Darcula` scheme, so new platform attributes still get sane dark colours.

The template never embeds a literal colour: every value is a palette role or an sRGB mix of palette roles (tokens such as `caretRow`, `searchBg`, `diffInsertBg`, `inlineHintBg`, `inlayBg`, `vcs1`–`vcs5`).

Activation (`resources/seed-colors.py`, run after `writeBoundary`) installs the scheme into every **already initialised** JetBrains product directory under `${XDG_CONFIG_HOME}/JetBrains` (a product is initialised when it has an `options/` directory):

- `<product>/colors/OneDarkMayon.icls` is created when absent. An existing same-named file with different content is left untouched, so an edited/imported copy is never overwritten. Product directories are never created.
- `options/colors.scheme.xml` is only written when it does not already select a colour scheme: a missing file gets the component, a component without `global_color_scheme` gets the missing element, and an empty `name` is filled in. An explicit selection is preserved byte-for-byte, and an unparseable file is left byte-identical.
- Symlinked files or directories are refused, writes are atomic, and a second activation with unchanged inputs reports `0 change(s)`. `DRY_RUN=1` rehearses without writing.

Because an explicit selection wins, a product that already names another scheme keeps it; `OneDarkMayon` is then available in *Settings → Editor → Color Scheme* for the user to pick and must be selected there. This is the current state on this host: IntelliJ IDEA names the plugin-provided `One Dark Vivid`, and the other product directories name `Islands Dark`; activation therefore installs only the scheme file and changes no selection. Selecting a scheme does not change the UI theme; the new Islands chrome keeps its own colours outside the editor scheme. A restart is required for the scheme file to be discovered. The terminal ANSI palette is not part of an `.icls` file (it lives in the terminal settings), so terminal colours are a separate setting; run/debug console output is mapped above.

## Files and removal

`default.nix`, `jetbrains.nix`, `checks.nix`, `scheme.nix`, `resources/onedark.icls.in`, `resources/seed-colors.py`, and `resources/test-seed.py` are owned by the feature; all Nix files are private and `checks.nix` is the registered public test hook. The scheme and the selection seeding are the only files activation writes; project `.idea` files are never touched.

Removing the feature removes IDE package declarations, the scheme installation and seeding from later activations, and its runtime-support selection. `colors/OneDarkMayon.icls` copies already written are not deleted, but the IDE drops an unknown scheme once the file is gone. Existing IDE settings, plugins, licenses, projects, and caches remain in user data directories.

Checks registered from `checks.nix`: `jetbrains-onedark-scheme` parses the rendered `.icls`, range-checks every colour, spot-checks the One Dark semantic mapping and verifies every palette role/token is used; `jetbrains-colors-seed` runs the seeder against a throwaway config home covering missing/empty/explicit/unparseable selection files, user scheme copies, uninitialised and symlinked product directories, dry runs and idempotency.
