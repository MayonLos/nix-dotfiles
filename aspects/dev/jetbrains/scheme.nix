{
  pkgs,
  lib,
  palette,
}:
# Renders the managed JetBrains editor colour scheme from the shared palette.
# resources/onedark.icls.in carries only option names (skeleton copied from the
# bundled Islands Dark scheme) and @token@ placeholders; the only colour source
# is aspects/appearance/appearance/onedark.nix plus lib/color-mix.nix mixes.
let
  colorMix = import ../../../lib/color-mix.nix { inherit lib; };
  p = palette;
  # .icls colour values are bare RRGGBB / RRGGBBAA digits, no leading '#'.
  hex = color: lib.removePrefix "#" color;
  # Ratio is the weight of the second token, matching lib/color-mix.nix.
  mix =
    base: toward: ratio:
    hex (colorMix.mixHex p.${base} p.${toward} ratio);
  values = {
    black = hex p.black;
    bg = hex p.bg;
    surface = hex p.surface;
    selection = hex p.selection;
    border = hex p.border;
    deep = hex p.deep;
    fg = hex p.fg;
    muted = hex p.muted;
    purple = hex p.purple;
    green = hex p.green;
    orange = hex p.orange;
    blue = hex p.blue;
    yellow = hex p.yellow;
    cyan = hex p.cyan;
    red = hex p.red;
    brightFg = hex p.brightFg;
    # All remaining tokens below are derived once here, so the template never
    # embeds a literal colour. Surfaces follow the Neovim adapter's blend
    # ratios where an editor surface already has a convention there.
    caretRow = mix "bg" "selection" 0.68;
    indentGuide = mix "bg" "border" 0.30;
    selectedIndentGuide = hex p.border;
    visualIndentGuide = mix "bg" "border" 0.22;
    whitespaces = mix "deep" "border" 0.45;
    whitespacesModified = mix "bg" "border" 0.55;
    rightMargin = mix "bg" "border" 0.35;
    tearline = hex p.border;
    selectedTearline = hex p.muted;
    methodSeparator = mix "bg" "border" 0.30;
    foldBg = hex p.surface;
    foldFg = hex p.muted;
    hintBorder = mix "bg" "border" 0.50;
    lookupBg = hex p.bg;
    documentationBg = hex p.surface;
    errorHintBg = mix "deep" "red" 0.35;
    informationHintBg = mix "deep" "blue" 0.30;
    questionHintBg = mix "deep" "blue" 0.22;
    notificationBg = mix "bg" "blue" 0.30;
    promotionBg = mix "bg" "blue" 0.30;
    inlineRefactorBg = mix "bg" "border" 0.25;
    searchBg = mix "bg" "blue" 0.28;
    textSearchBg = mix "bg" "cyan" 0.22;
    identifierCaretBg = mix "surface" "blue" 0.18;
    writeIdentifierBg = mix "surface" "red" 0.18;
    writeSearchBg = mix "bg" "red" 0.26;
    matchedBraceBg = mix "surface" "blue" 0.22;
    unmatchedBraceBg = mix "deep" "red" 0.40;
    diffInsertBg = mix "bg" "green" 0.18;
    diffDeleteBg = mix "bg" "red" 0.18;
    diffModifyBg = mix "bg" "blue" 0.18;
    diffConflictBg = mix "bg" "red" 0.35;
    vcs1 = mix "deep" "green" 0.26;
    vcs2 = mix "deep" "green" 0.18;
    vcs3 = mix "deep" "blue" 0.20;
    vcs4 = mix "deep" "red" 0.20;
    vcs5 = mix "deep" "purple" 0.20;
    consoleBg = hex p.deep;
    annotation = hex p.muted;
    annotationsLastCommit = hex p.fg;
    docGuide = mix "deep" "green" 0.35;
    docLink = hex p.blue;
    breadcrumbBg = hex p.surface;
    breadcrumbHoverBg = hex p.selection;
    executionPointBg = mix "deep" "blue" 0.45;
    injectedBg = mix "deep" "cyan" 0.20;
    smartCastBg = mix "deep" "green" 0.25;
    notTopFrameBg = mix "deep" "blue" 0.32;
    inlayBg = mix "bg" "border" 0.22;
    inlayFg = hex p.muted;
    inlineHintBg = hex p.surface;
    inlineHintFg = hex p.muted;
    inlineHintCurrentBg = hex p.selection;
    inlineHintCurrentFg = hex p.fg;
    inlineHintHighlightedBg = mix "selection" "blue" 0.25;
    inlineHintHighlightedFg = hex p.brightFg;
    quteBg = hex p.surface;
    codeLensBorder = mix "bg" "border" 0.35;
    breakpointBg = mix "deep" "red" 0.40;
    breakpointStripe = hex p.red;
    coverageFull = hex p.green;
    coverageNone = hex p.red;
    coveragePartial = hex p.yellow;
    ignoredInsertedBorder = mix "bg" "green" 0.45;
    ignoredDeletedBorder = mix "bg" "red" 0.45;
    ignoredModifiedBorder = mix "bg" "blue" 0.45;
    selectionAlpha = hex p.selection + "80";
  };
  names = builtins.attrNames values;
  template = builtins.readFile ./resources/onedark.icls.in;
in
{
  inherit values;
  file = pkgs.writeText "OneDarkMayon.icls" (
    lib.replaceStrings (map (name: "@${name}@") names) (map (name: values.${name}) names) template
  );
}
