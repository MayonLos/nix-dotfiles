# Private factory: seed defaults, never a Home Manager settings.json source.
{ palette }:
let
  p = palette;
in
{
  "workbench.colorTheme" = "One Dark Pro";
  "editor.fontFamily" = "'${p.fonts.mono}', monospace";
  "editor.fontSize" = 15;
  "editor.fontLigatures" = true;
  "editor.minimap.enabled" = false;
  "editor.bracketPairColorization.enabled" = false;
  "workbench.startupEditor" = "none";
  "extensions.ignoreRecommendations" = true;
  "workbench.activityBar.location" = "default";
  "workbench.editor.tabActionCloseVisibility" = "active";
  "workbench.editor.tabSizing" = "shrink";
  "window.commandCenter" = false;
  "workbench.secondarySideBar.defaultVisibility" = "hidden";
  # Dense but calm: remove the second navigation row and the stacked editors,
  # keep the caret/scroll motion close to the desktop's 120-220 ms feel.
  "breadcrumbs.enabled" = false;
  "editor.stickyScroll.enabled" = false;
  "editor.cursorBlinking" = "smooth";
  "editor.cursorSmoothCaretAnimation" = "on";
  "editor.smoothScrolling" = true;
  "workbench.list.smoothScrolling" = true;
  "editor.lineHeight" = 1.6;
  "editor.padding.top" = 8;
  "editor.padding.bottom" = 8;
  "editor.renderWhitespace" = "selection";
  "editor.guides.highlightActiveIndentation" = "always";
  "workbench.tree.indent" = 16;
  "workbench.tree.renderIndentGuides" = "onHover";
  "workbench.editor.tabActionLocation" = "right";
  "terminal.integrated.fontFamily" = "'${p.fonts.mono}'";
  "terminal.integrated.fontSize" = 15;
  "terminal.integrated.lineHeight" = 1.2;
  "workbench.colorCustomizations" = {
    foreground = p.brightFg;
    focusBorder = p.blue;
    "widget.border" = p.border;
    "editor.background" = p.deep;
    "editor.foreground" = p.brightFg;
    "editorLineNumber.foreground" = p.muted;
    "editorLineNumber.activeForeground" = p.fg;
    "editor.lineHighlightBackground" = p.bg;
    "editor.selectionBackground" = p.selection;
    "editor.inactiveSelectionBackground" = p.selection + "80";
    "editorCursor.foreground" = p.blue;
    "editorWhitespace.foreground" = p.border + "80";
    "editorIndentGuide.background1" = p.surface;
    "editorIndentGuide.activeBackground1" = p.border;
    "editorGroup.border" = p.border;
    "editorGroupHeader.tabsBackground" = p.bg;
    "editorGroupHeader.tabsBorder" = p.border;
    "tab.activeBackground" = p.deep;
    "tab.activeForeground" = p.brightFg;
    "tab.inactiveBackground" = p.bg;
    "tab.inactiveForeground" = p.fg;
    "tab.border" = p.surface;
    "tab.activeBorderTop" = p.blue;
    "tab.unfocusedActiveBorderTop" = p.blue + "80";
    "tab.activeBorder" = p.deep;
    "tab.unfocusedActiveBorder" = p.deep;
    "tab.activeModifiedBorder" = p.orange;
    "tab.inactiveModifiedBorder" = p.orange;
    "activityBar.background" = p.bg;
    "activityBar.foreground" = p.brightFg;
    "activityBar.inactiveForeground" = p.fg;
    "activityBar.border" = p.border;
    "activityBar.activeBorder" = p.blue;
    "activityBar.activeBackground" = p.bg;
    "activityBarBadge.background" = p.selection;
    "activityBarBadge.foreground" = p.brightFg;
    "sideBar.background" = p.bg;
    "sideBar.foreground" = p.brightFg;
    "sideBar.border" = p.border;
    "sideBarTitle.foreground" = p.fg;
    "sideBarSectionHeader.background" = p.bg;
    "sideBarSectionHeader.border" = p.surface;
    "list.activeSelectionBackground" = p.selection;
    "list.activeSelectionForeground" = p.brightFg;
    "list.inactiveSelectionBackground" = p.surface;
    "list.inactiveSelectionForeground" = p.brightFg;
    "list.focusOutline" = p.blue;
    "list.hoverBackground" = p.surface;
    "list.highlightForeground" = p.blue;
    "titleBar.activeBackground" = p.bg;
    "titleBar.activeForeground" = p.brightFg;
    "titleBar.inactiveBackground" = p.bg;
    "titleBar.inactiveForeground" = p.fg;
    "titleBar.border" = p.border;
    "statusBar.background" = p.bg;
    "statusBar.foreground" = p.fg;
    "statusBar.border" = p.border;
    "statusBar.noFolderBackground" = p.bg;
    "statusBar.noFolderForeground" = p.fg;
    "statusBar.debuggingBackground" = p.orange;
    "statusBar.debuggingForeground" = p.black;
    "statusBarItem.remoteBackground" = p.surface;
    "statusBarItem.remoteForeground" = p.blue;
    "statusBarItem.prominentBackground" = p.surface;
    "statusBarItem.hoverBackground" = p.selection;
    "panel.background" = p.deep;
    "panel.border" = p.border;
    "panelTitle.activeBorder" = p.blue;
    "panelTitle.activeForeground" = p.brightFg;
    "panelTitle.inactiveForeground" = p.fg;
    "terminal.background" = p.deep;
    "terminal.foreground" = p.brightFg;
    "terminal.selectionBackground" = p.selection;
    "terminalCursor.foreground" = p.blue;
    "terminal.ansiBlack" = p.black;
    "terminal.ansiRed" = p.red;
    "terminal.ansiGreen" = p.green;
    "terminal.ansiYellow" = p.yellow;
    "terminal.ansiBlue" = p.blue;
    "terminal.ansiMagenta" = p.purple;
    "terminal.ansiCyan" = p.cyan;
    "terminal.ansiWhite" = p.fg;
    "terminal.ansiBrightBlack" = p.muted;
    "terminal.ansiBrightRed" = p.red;
    "terminal.ansiBrightGreen" = p.green;
    "terminal.ansiBrightYellow" = p.yellow;
    "terminal.ansiBrightBlue" = p.blue;
    "terminal.ansiBrightMagenta" = p.purple;
    "terminal.ansiBrightCyan" = p.cyan;
    "terminal.ansiBrightWhite" = p.brightFg;
    "input.background" = p.deep;
    "input.foreground" = p.brightFg;
    "input.border" = p.border;
    "dropdown.background" = p.bg;
    "dropdown.border" = p.border;
    "button.background" = p.selection;
    "button.foreground" = p.brightFg;
    "button.hoverBackground" = p.surface;
    "editorWidget.background" = p.bg;
    "editorWidget.border" = p.border;
    "editorSuggestWidget.background" = p.bg;
    "editorSuggestWidget.foreground" = p.brightFg;
    "editorSuggestWidget.border" = p.border;
    "editorSuggestWidget.selectedBackground" = p.selection;
    "editorSuggestWidget.selectedForeground" = p.brightFg;
    "editorSuggestWidget.highlightForeground" = p.blue;
    "editorSuggestWidget.focusHighlightForeground" = p.blue;
    "quickInput.background" = p.bg;
    "quickInput.foreground" = p.brightFg;
    "quickInputList.focusBackground" = p.selection;
    "quickInputList.focusForeground" = p.brightFg;
    "notificationCenterHeader.background" = p.bg;
    "notifications.background" = p.bg;
    "notifications.foreground" = p.brightFg;
    "notifications.border" = p.border;
    "diffEditor.insertedLineBackground" = p.green + "14";
    "diffEditor.removedLineBackground" = p.red + "14";
    "diffEditor.insertedTextBackground" = p.green + "1f";
    "diffEditor.removedTextBackground" = p.red + "1f";
    "diffEditor.border" = p.border;
    "diffEditor.diagonalFill" = p.surface;
    # Scrollbars, overview ruler and find widgets: border/selection roles only,
    # never a saturated block of blue.
    "scrollbar.shadow" = p.black;
    "scrollbarSlider.background" = p.selection;
    "scrollbarSlider.hoverBackground" = p.surface;
    "scrollbarSlider.activeBackground" = p.border;
    "editorOverviewRuler.border" = p.border;
    "editorOverviewRuler.findMatchForeground" = p.yellow;
    "editorOverviewRuler.selectionHighlightForeground" = p.blue;
    "editorOverviewRuler.modifiedForeground" = p.orange;
    "editorOverviewRuler.addedForeground" = p.green;
    "editorOverviewRuler.deletedForeground" = p.red;
    "editor.hoverHighlightBackground" = p.selection + "80";
    "editor.findMatchBackground" = p.yellow + "33";
    "editor.findMatchHighlightBackground" = p.yellow + "1a";
    "editor.findRangeHighlightBackground" = p.selection + "80";
    "editor.wordHighlightBackground" = p.selection + "80";
    "editor.wordHighlightStrongBackground" = p.selection;
    "editor.selectionHighlightBackground" = p.selection + "66";
    "editorBracketMatch.background" = p.selection;
    "editorBracketMatch.border" = p.border;
    "editorGutter.background" = p.deep;
    "editorGutter.modifiedBackground" = p.orange;
    "editorGutter.addedBackground" = p.green;
    "editorGutter.deletedBackground" = p.red;
    "editorHoverWidget.background" = p.bg;
    "editorHoverWidget.foreground" = p.brightFg;
    "editorHoverWidget.border" = p.border;
    "editorHoverWidget.statusBarBackground" = p.surface;
    "editorStickyScroll.background" = p.bg;
    "editorStickyScrollHover.background" = p.selection;
    "editorWidget.resizeBorder" = p.blue;
    "peekView.border" = p.blue;
    "peekViewEditor.background" = p.deep;
    "peekViewEditor.matchHighlightBackground" = p.selection;
    "peekViewResult.background" = p.bg;
    "peekViewResult.selectionBackground" = p.selection;
    "peekViewResult.selectionForeground" = p.brightFg;
    "peekViewTitle.background" = p.surface;
    "peekViewTitleLabel.foreground" = p.brightFg;
    "peekViewTitleDescription.foreground" = p.fg;
    "menu.background" = p.bg;
    "menu.foreground" = p.brightFg;
    "menu.border" = p.border;
    "menu.selectionBackground" = p.selection;
    "menu.selectionForeground" = p.brightFg;
    "menu.separatorBackground" = p.border;
    "menubar.selectionBackground" = p.selection;
    "menubar.selectionForeground" = p.brightFg;
    "badge.background" = p.selection;
    "badge.foreground" = p.brightFg;
    "progressBar.background" = p.blue;
    "sash.hoverBorder" = p.blue;
    "widget.shadow" = p.black;
    "tree.indentGuidesStroke" = p.border;
    "tree.inactiveIndentGuidesStroke" = p.surface;
    "editorCodeLens.foreground" = p.muted;
    "editorLink.activeForeground" = p.cyan;
    "editorError.foreground" = p.red;
    "editorWarning.foreground" = p.yellow;
    "editorInfo.foreground" = p.cyan;
    "editorHint.foreground" = p.muted;
    "list.errorForeground" = p.red;
    "list.warningForeground" = p.yellow;
    "sideBarSectionHeader.foreground" = p.fg;
    "tab.hoverBackground" = p.surface;
    "tab.unfocusedHoverBackground" = p.surface;
    "activityBarTop.foreground" = p.brightFg;
    "commandCenter.background" = p.bg;
    "commandCenter.border" = p.border;
    "commandCenter.foreground" = p.brightFg;
  };
  # Keep the upstream One Dark Pro grammar/scopes, with readable shared roles.
  "editor.tokenColorCustomizations" = {
    comments = p.fg;
    keywords = p.brightFg;
    strings = p.green;
    numbers = p.orange;
    functions = p.blue;
    types = p.cyan;
    variables = p.brightFg;
    textMateRules = [
      {
        scope = [
          "keyword"
          "keyword.operator"
          "keyword.operator.assignment"
          "keyword.operator.arithmetic"
          "keyword.operator.c"
          "keyword.operator.cpp"
          "keyword.operator.assignment.c"
          "keyword.operator.assignment.cpp"
          "keyword.operator.arithmetic.c"
          "keyword.operator.arithmetic.cpp"
          "keyword.operator.comparison.c"
          "keyword.operator.comparison.cpp"
          "keyword.operator.increment.c"
          "keyword.operator.increment.cpp"
          "keyword.operator.decrement.c"
          "keyword.operator.decrement.cpp"
          "keyword.operator.bitwise.shift.c"
          "keyword.operator.bitwise.shift.cpp"
          "punctuation.separator.c"
          "punctuation.separator.cpp"
          "storage"
          "storage.type"
          "storage.modifier"
          "punctuation.separator.statement.nix"
        ];
        settings.foreground = p.brightFg;
      }
      {
        scope = [
          "comment"
          "punctuation.definition.comment"
          "comment.line.double-slash"
          "comment.block.documentation"
        ];
        settings = {
          foreground = p.fg;
          fontStyle = "";
        };
      }
      {
        scope = "variable.parameter";
        settings = {
          foreground = p.brightFg;
          fontStyle = "";
        };
      }
    ];
  };
}
