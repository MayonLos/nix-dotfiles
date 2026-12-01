-- One Dark owns syntax/plugin highlights; this adapter restores only the
-- editor surfaces (windows, floats, menus, panels, statusline) without
-- maintaining a second syntax theme.
local M = {}
local configured = false
local util = require("mayon.util")

local function blend(foreground, background, alpha)
	local function channel(hex, offset)
		return tonumber(hex:sub(offset, offset + 1), 16)
	end
	local result = { "#" }
	for offset = 2, 6, 2 do
		local value = math.floor(channel(foreground, offset) * alpha + channel(background, offset) * (1 - alpha) + 0.5)
		result[#result + 1] = string.format("%02x", value)
	end
	return table.concat(result)
end

M.blend = blend

function M.float_edge()
	local c = require("mayon.generated.theme").palette
	return blend(c.border, c.bg, 0.9)
end

-- One palette-backed definition for every editing mode. The same table drives
-- the cursor color, the statusline mode mark and the highlight group named here;
-- no second copy of the mode palette exists elsewhere.
local mode_groups = {
	MayonModeNormal = "blue",
	MayonModeInsert = "green",
	MayonModeVisual = "yellow",
	MayonModeReplace = "red",
	MayonModeCommand = "cyan",
}
local modes = {
	n = "MayonModeNormal",
	i = "MayonModeInsert",
	v = "MayonModeVisual",
	V = "MayonModeVisual",
	["\22"] = "MayonModeVisual",
	s = "MayonModeVisual",
	S = "MayonModeVisual",
	["\19"] = "MayonModeVisual",
	R = "MayonModeReplace",
	r = "MayonModeReplace",
	c = "MayonModeCommand",
	["!"] = "MayonModeVisual",
	t = "MayonModeCommand",
}

local function mode_group(mode)
	mode = tostring(mode or "n")
	return modes[mode] or modes[mode:sub(1, 1)] or modes.n
end

function M.mode_highlight(mode)
	return mode_group(mode)
end

-- Resolve a mode to its palette token name ("blue"/"green"/...); callers read
-- the palette once rather than re-parsing a highlight group on every redraw.
function M.mode_token(mode)
	return mode_groups[mode_group(mode)]
end

function M.mode_color(mode)
	local c = require("mayon.generated.theme").palette
	local value = c[M.mode_token(mode)] or c.blue
	return tonumber(value:sub(2), 16)
end

-- Set the cursor (and current-line number) to the active mode color exactly
-- once per mode change, rather than re-deriving highlights on every redraw.
local function apply_mode()
	local c = require("mayon.generated.theme").palette
	local color = M.mode_color(vim.fn.mode(1))
	vim.api.nvim_set_hl(0, "Cursor", { fg = c.bg, bg = color, bold = true })
	vim.api.nvim_set_hl(0, "CursorLineNr", {
		fg = color,
		bg = blend(c.blue, c.bg, 0.035),
		bold = true,
	})
end

local function overrides()
	local c = require("mayon.generated.theme").palette
	local ctx = {
		palette = c,
		set = function(name, values)
			vim.api.nvim_set_hl(0, name, values)
		end,
		blend = blend,
		edge = M.float_edge(),
		selection = blend(c.blue, c.bg, 0.10),
		inactive_bg = c.bg,
		mode_groups = mode_groups,
	}
	local links = {}
	for _, module in ipairs({
		require("mayon.ui.theme.core"),
		require("mayon.ui.theme.diagnostics"),
		require("mayon.ui.theme.statusline"),
		require("mayon.ui.theme.floats"),
		require("mayon.ui.theme.pickers"),
		require("mayon.ui.theme.markdown"),
		require("mayon.ui.theme.ai"),
		require("mayon.ui.theme.compat"),
	}) do
		for name, target in pairs(module.apply(ctx)) do
			links[name] = target
		end
	end
	for name, target in pairs(links) do
		vim.api.nvim_set_hl(0, name, { link = target })
	end
end

-- The packaged editor applies the build-time highlight cache, which was
-- compiled while this same override pass ran. The ColorScheme event that
-- `:colorscheme onedark` fires from M.setup() would therefore re-derive
-- identical groups; skipping that one event keeps startup to a single pass.
-- Later ColorScheme events (user :colorscheme, plugin refreshes) still apply.
local cached_apply_pending = false
local function on_colorscheme()
	if cached_apply_pending then
		cached_apply_pending = false
		return
	end
	overrides()
end

local function configure()
	if configured then
		return
	end
	configured = true
	local c = require("mayon.generated.theme").palette
	require("onedark").setup({
		style = "darker",
		transparent = false,
		term_colors = false,
		toggle_style_list = { "darker" },
		code_style = { comments = "italic" },
		colors = {
			black = c.black,
			bg0 = c.bg,
			bg1 = c.bg,
			bg2 = c.selection,
			bg3 = c.selection,
			bg_blue = c.blue,
			bg_yellow = c.yellow,
			dark_cyan = blend(c.cyan, c.deep, 0.12),
			dark_red = blend(c.red, c.deep, 0.12),
			dark_yellow = blend(c.yellow, c.deep, 0.12),
			dark_purple = blend(c.blue, c.deep, 0.12),
			diff_add = blend(c.green, c.bg, 0.12),
			diff_delete = blend(c.red, c.bg, 0.12),
			diff_change = blend(c.blue, c.bg, 0.12),
			diff_text = blend(c.blue, c.bg, 0.18),
			bg_d = c.bg,
			fg = c.brightFg,
			comment = c.fg,
			grey = c.border,
			light_grey = c.muted,
			blue = c.blue,
			cyan = c.cyan,
			purple = c.blue,
			green = c.green,
			orange = c.orange,
			yellow = c.yellow,
			red = c.red,
		},
	})
	vim.api.nvim_create_autocmd("ColorScheme", {
		group = vim.api.nvim_create_augroup("MayonTheme", { clear = true }),
		callback = on_colorscheme,
	})
end

function M.apply()
	configure()
	vim.o.background = "dark"
	-- colorscheme() is the plugin's non-recursive loader; load() runs :colorscheme.
	local ok, cached = false, nil
	if not vim.g.mayon_compile_theme then
		ok, cached = pcall(require, "mayon.generated_highlights")
	end
	if ok then
		vim.cmd("hi clear")
		for name, value in pairs(cached) do
			vim.api.nvim_set_hl(0, name, value)
		end
		-- The cache already contains the override groups; tell the pending
		-- ColorScheme event below to skip the duplicate pass.
		cached_apply_pending = true
	else
		-- Development configs can change the adapter without rebuilding its cache.
		require("onedark").colorscheme()
	end
	vim.g.colors_name = "onedark"
	require("mayon.ui.theme.terminal").apply_ansi(require("mayon.generated.theme").ansi)
end
function M.setup()
	-- One rounded frame for every float that does not pass an explicit border.
	vim.o.winborder = util.border
	vim.cmd.colorscheme("onedark")

	-- Only the focused document draws its cursorline. An inactive document maps
	-- its cursor-line groups to NormalNC/LineNr; the original links are restored
	-- on focus. This touches two known links instead of parsing and rebuilding a
	-- stateful 'winhighlight' string on every window switch.
	local inactive_links = setmetatable({}, { __mode = "k" })
	local function document_window()
		local buf = vim.api.nvim_get_current_buf()
		return vim.bo[buf].buftype == "" and not vim.b[buf].snacks_dashboard
	end
	local function clean_document_surface()
		if vim.api.nvim_win_get_config(0).relative ~= "" then
			return
		end
		local links = util.winhl_parse(vim.wo.winhighlight)
		for from, to in pairs(links) do
			if
				to:match("^SnacksDashboard")
				or ((from == "Normal" or from == "NormalNC") and to == "NormalFloat")
				or (from == "WinBar" and to == "MayonPanelTitle")
				or (from == "WinSeparator" and to == "FloatBorder")
				or (from == "CursorLine" and to == "PmenuSel")
			then
				links[from] = nil
			end
		end
		vim.wo.winhighlight = util.winhl_string(links)
	end
	local function deactivate()
		if not document_window() then
			return
		end
		local win = vim.api.nvim_get_current_win()
		-- Keep the first saved original: a WinLeave without a matching WinEnter
		-- (noautocmd focus changes) must not record the inactive mapping itself.
		if not inactive_links[win] then
			local links = util.winhl_parse(vim.wo[win].winhighlight)
			local saved = { CursorLine = links.CursorLine, CursorLineNr = links.CursorLineNr }
			if saved.CursorLine == "NormalNC" then
				saved.CursorLine = nil
			end
			if saved.CursorLineNr == "LineNr" then
				saved.CursorLineNr = nil
			end
			inactive_links[win] = saved
		end
		util.winhl(win, { CursorLine = "NormalNC", CursorLineNr = "LineNr" })
	end
	local function activate()
		local win = vim.api.nvim_get_current_win()
		local saved = inactive_links[win]
		if saved then
			inactive_links[win] = nil
			local current = util.winhl_parse(vim.wo[win].winhighlight)
			if current.CursorLine == "NormalNC" then
				util.winhl(win, {
					CursorLine = saved.CursorLine or false,
					CursorLineNr = saved.CursorLineNr or false,
				})
			end
		end
		if document_window() then
			clean_document_surface()
		end
	end
	local group = vim.api.nvim_create_augroup("MayonActiveSurface", { clear = true })
	vim.api.nvim_create_autocmd("WinLeave", { group = group, callback = deactivate })
	vim.api.nvim_create_autocmd({ "WinEnter", "BufWinEnter" }, {
		group = group,
		callback = function()
			activate()
			apply_mode()
		end,
	})
	vim.api.nvim_create_autocmd("WinClosed", {
		group = group,
		callback = function(ev)
			inactive_links[tonumber(ev.match)] = nil
		end,
	})
	vim.api.nvim_create_autocmd("ModeChanged", { group = group, callback = apply_mode })
	apply_mode()
end

M.refresh = overrides

return M
