# Science

Installs and integrates scientific desktop applications. Only GNU Octave is
declared today; later science tools belong in this feature instead of another
one-package feature.

## Input

No schema, quirk or host input. Select the feature through a bundle or with
`includes = [ den.aspects.science ]`. Packages come from the locked stable
`pkgs` instance.

## Output

`pkgs.octaveFull` is installed as the `octave` command and its
`org.octave.Octave` desktop entry, with no wrapper of this repository's own. In
the locked nixpkgs, `octaveFull` only adds the GUI build (`enableQt = true`) on
top of `octave`; it does **not** pull in the `octavePackages` toolboxes. Adding
a toolbox later means changing the package expression to
`octaveFull.withPackages (ps: [ ... ])`; each toolbox is compiled against this
exact Octave and is not in the binary cache.

On 26.11 the GUI is built against Qt 6 (`octave 11.3.0` links `qtbase-6.12`),
so the session-wide `QT_QPA_PLATFORMTHEME=qt6ct` and the shared One Dark Qt 6
palette apply directly; the former qt5ct wrapper and desktop-entry rewrite were
removed. The session no longer ships qt5ct: Octave and MATLAB bundle Qt 6, and
Qt 5 tools such as TeX Live's dvisvgm/asymptote keep their own defaults.

## Boundaries

Octave is Qt 6 on 26.11 and uses the session-wide Qt environment. The feature
does not install toolboxes, Java/MEX build dependencies, or MATLAB compatibility
shims. Editor support already comes from the Neovim treesitter
registration that maps the `octave` filetype to the MATLAB grammar; this feature
adds no editor configuration.

## Owned files and state

This feature owns `default.nix`, this README, and the HM package link. It writes no activation script, systemd unit or MIME entry.

Octave's own settings, command history and scripts live under the user's
`~/.config/octave` and `~/.local/share/octave` (or the corresponding XDG
overrides); they are user state and are not seeded, migrated or deleted here.
Removing the feature removes the package and desktop entry and leaves that state
on disk.

## Verification

The package (`octave-11.3.0`) was built from the locked nixpkgs and its GUI
linkage against Qt 6 was checked statically; GUI rendering and desktop-launcher
behaviour need a graphical session.
