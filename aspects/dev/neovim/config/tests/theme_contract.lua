-- Theme contract: the palette is the only color source, surfaces stay on the
-- single canvas, and the One Dark adapter is the active colorscheme. Runs on the
-- packaged wrapper, where highlights come from the build-time bytecode cache.
local palette = require("mayon.generated.theme").palette
local theme = require("mayon.ui.theme")

local function number(hex)
	return tonumber(hex:gsub("#", ""), 16)
end

local function assert_group(name, expected)
	local hl = vim.api.nvim_get_hl(0, { name = name })
	for key, value in pairs(expected) do
		assert(
			hl[key] == value,
			("highlight %s.%s = %s, expected %s"):format(name, key, tostring(hl[key]), tostring(value))
		)
	end
end

assert(vim.g.colors_name == "onedark", "One Dark must be the active colorscheme")
assert(vim.o.background == "dark" and vim.o.termguicolors, "theme requires dark truecolor")
assert(vim.o.winborder == require("mayon.util").border, "every default float uses the configured border")
assert(vim.g.mayon_transparent == nil, "transparency stays owned by Kitty, not by the theme")

-- Editor canvas and float surfaces share the palette background.
assert_group("Normal", { fg = number(palette.brightFg), bg = number(palette.bg) })
assert_group("NormalFloat", { bg = number(palette.bg) })
assert_group("NormalNC", { fg = number(palette.fg), bg = number(palette.bg) })
assert_group("WinBar", { fg = number(palette.muted), bg = number(palette.bg) })
assert_group("WinBarNC", { fg = number(palette.muted), bg = number(palette.bg) })
assert_group("FloatBorder", { fg = number(theme.float_edge()), bg = number(palette.bg) })
assert_group("Pmenu", { bg = number(palette.bg) })
assert_group("StatusLine", { bg = number(palette.bg) })
assert_group("StatusLineNC", { bg = number(palette.bg) })
assert_group("TabLine", { bg = number(palette.bg), fg = number(palette.fg) })
assert_group("TabLineSel", { bg = number(palette.selection), fg = number(palette.brightFg) })

-- Diagnostic colors only tint markers and text roles.
assert_group("DiagnosticError", { fg = number(palette.red) })
assert_group("DiagnosticWarn", { fg = number(palette.yellow) })
assert_group("DiagnosticInfo", { fg = number(palette.cyan) })
-- Hint stays muted; only Error/Warn/Info carry a severity color.
assert_group("DiagnosticHint", { fg = number(palette.muted) })
assert_group("DiagnosticOk", { fg = number(palette.green) })

-- Search and cursorline are palette-derived surfaces (blends), so assert an
-- explicit background rather than guessing: they must differ from Normal and
-- stay dark.
local normal_bg = number(palette.bg)
for _, name in ipairs({ "Visual", "Search", "CursorLine" }) do
	local hl = vim.api.nvim_get_hl(0, { name = name })
	local brightness = 0
	for offset = 1, 6, 2 do
		brightness = brightness + tonumber(("%06x"):format(hl.bg or normal_bg):sub(offset, offset + 1), 16)
	end
	assert(hl.bg and hl.bg ~= normal_bg, name .. " must define a distinct surface")
	local bg_brightness = 0
	for offset = 1, 6, 2 do
		bg_brightness = bg_brightness + tonumber(("%06x"):format(normal_bg):sub(offset, offset + 1), 16)
	end
	assert(brightness <= bg_brightness + 3 * 32, name .. " surface is not a subdued palette blend")
end

-- Removed plugin surfaces must not come back. ComplHint/ComplHintMore are
-- Neovim native defaults; the theme no longer overrides them.
for _, name in ipairs({ "SatelliteBar", "SatelliteBarNC", "InclineNormal", "InclineNormalNC" }) do
	local hl = vim.api.nvim_get_hl(0, { name = name })
	assert(vim.tbl_isempty(hl), "removed highlight group is defined again: " .. name)
end
for _, name in ipairs({ "ComplHint", "ComplHintMore" }) do
	local hl = vim.api.nvim_get_hl(0, { name = name })
	assert(hl.link ~= nil, "native " .. name .. " default must stay a link, not a theme override")
end

-- The mode palette stays single-sourced: mode groups and the mode mark use the
-- same palette entries.
local mode_groups = {
	MayonModeNormal = "blue",
	MayonModeInsert = "green",
	MayonModeVisual = "yellow",
	MayonModeReplace = "red",
	MayonModeCommand = "cyan",
}
for name, color in pairs(mode_groups) do
	assert_group(name, { fg = number(palette[color]) })
end

print(("Theme contract passed: %d palette colors"):format(vim.tbl_count(palette)))
