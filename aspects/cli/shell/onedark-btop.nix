{ palette }:
let
  # Banner and followed-process surfaces are dark palette tints, not saturated
  # blocks: btop prints bright text over them and the TUI language avoids fills.
  mix =
    base: tint: percent:
    import ./color-mix.nix { inherit base tint percent; };
  bannerBg = mix palette.deep palette.blue 20;
  pauseBg = mix palette.deep palette.yellow 22;
  followBg = mix palette.deep palette.blue 22;
  followedBg = mix palette.deep palette.blue 14;
in
''
  theme[main_bg]="${palette.deep}"
  theme[main_fg]="${palette.brightFg}"
  theme[title]="${palette.brightFg}"
  theme[hi_fg]="${palette.blue}"
  theme[selected_bg]="${palette.selection}"
  theme[selected_fg]="${palette.brightFg}"
  theme[inactive_fg]="${palette.fg}"
  # Axis/label ink steps down to the secondary foreground; data keeps bright ink.
  theme[graph_text]="${palette.fg}"
  theme[meter_bg]="${palette.selection}"
  theme[proc_misc]="${palette.cyan}"
  # Box outlines are quiet chrome (surface), divide lines match the SELECTION
  # rule shared with the Rust TUIs; titles and meters carry the hierarchy.
  theme[cpu_box]="${palette.surface}"
  theme[mem_box]="${palette.surface}"
  theme[net_box]="${palette.surface}"
  theme[proc_box]="${palette.surface}"
  theme[div_line]="${palette.selection}"
  theme[temp_start]="${palette.green}"
  theme[temp_mid]="${palette.yellow}"
  theme[temp_end]="${palette.red}"
  theme[cpu_start]="${palette.blue}"
  theme[cpu_mid]="${palette.cyan}"
  theme[cpu_end]="${palette.cyan}"
  # Memory meters: gray-free space, cyan/blue available, a muted purple-to-blue
  # gradient for reclaimable cache and blue/cyan for active usage.
  theme[free_start]="${palette.surface}"
  theme[free_mid]="${palette.border}"
  theme[free_end]="${palette.muted}"
  theme[cached_start]="${palette.purple}"
  theme[cached_mid]="${palette.blue}"
  theme[cached_end]="${palette.cyan}"
  theme[available_start]="${palette.cyan}"
  theme[available_mid]="${palette.blue}"
  theme[available_end]="${palette.blue}"
  theme[used_start]="${palette.blue}"
  theme[used_mid]="${palette.cyan}"
  theme[used_end]="${palette.cyan}"
  theme[download_start]="${palette.blue}"
  theme[download_mid]="${palette.cyan}"
  theme[download_end]="${palette.cyan}"
  theme[upload_start]="${palette.blue}"
  theme[upload_mid]="${palette.cyan}"
  theme[upload_end]="${palette.cyan}"
  # The process gradient reads as a usage heat scale; values stay short columns.
  theme[process_start]="${palette.green}"
  theme[process_mid]="${palette.yellow}"
  theme[process_end]="${palette.red}"
  # Banner, pause and followed-process states use dark tints with bright ink.
  theme[proc_pause_bg]="${pauseBg}"
  theme[proc_follow_bg]="${followBg}"
  theme[proc_banner_bg]="${bannerBg}"
  theme[proc_banner_fg]="${palette.brightFg}"
  theme[followed_bg]="${followedBg}"
  theme[followed_fg]="${palette.brightFg}"
''
