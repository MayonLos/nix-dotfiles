-- Floating windows, popup menus, completion kinds, notifications and message
-- surfaces. All share the editor canvas; the float edge is the only border tint.
local M = {}

function M.apply(ctx)
	local c = ctx.palette
	local set = ctx.set
	local blend = ctx.blend
	local edge = ctx.edge
	local selection = ctx.selection
	vim.api.nvim_set_hl(0, "NormalFloat", { fg = c.brightFg, bg = c.bg })
	vim.api.nvim_set_hl(0, "FloatBorder", { fg = edge, bg = c.bg })
	vim.api.nvim_set_hl(0, "FloatTitle", { fg = c.fg, bg = c.bg })
	-- Neogit remaps these names inside its own highlight namespace. Use
	-- concrete colors to avoid a FloatBorder -> NeogitFloatBorder link cycle.
	vim.api.nvim_set_hl(0, "NeogitNormal", { fg = c.brightFg, bg = c.bg })
	vim.api.nvim_set_hl(0, "NeogitNormalFloat", { fg = c.brightFg, bg = c.bg })
	vim.api.nvim_set_hl(0, "NeogitFloatBorder", { fg = edge, bg = c.bg })
	vim.api.nvim_set_hl(0, "NeogitFloatHeader", { fg = c.muted, bg = c.bg })

	set("Pmenu", { fg = c.brightFg, bg = c.bg })
	set("PmenuSel", { fg = c.brightFg, bg = c.selection, bold = true })
	set("PmenuKind", { fg = c.blue, bg = c.bg })
	set("PmenuKindSel", { fg = c.blue, bg = c.selection })
	set("PmenuExtra", { fg = c.muted, bg = c.bg })
	set("PmenuExtraSel", { fg = c.fg, bg = c.selection })
	set("PmenuBorder", { fg = edge, bg = c.bg })
	set("PmenuSbar", { bg = c.bg })
	set("PmenuThumb", { bg = c.border })
	set("PmenuMatch", { fg = c.blue, bg = c.bg, bold = true })
	set("PmenuMatchSel", { fg = c.blue, bg = c.selection, bold = true })
	set("SnippetTabstopActive", { bg = c.selection, underline = true, sp = c.cyan })
	-- Completion kind icons follow One Dark semantic hues.
	local kind_colors = {
		Function = c.blue,
		Method = c.blue,
		Constructor = c.blue,
		Variable = c.cyan,
		Field = c.cyan,
		Property = c.cyan,
		Class = c.yellow,
		Struct = c.yellow,
		Interface = c.yellow,
		Enum = c.yellow,
		TypeParameter = c.yellow,
		Constant = c.orange,
		Value = c.orange,
		EnumMember = c.orange,
		Unit = c.orange,
		Keyword = c.blue,
		Snippet = c.green,
		Color = c.green,
		File = c.fg,
		Folder = c.blue,
		Reference = c.cyan,
		Event = c.yellow,
		Operator = c.cyan,
		Text = c.fg,
	}
	for name in pairs(require("mayon.kinds")) do
		set("MayonCompletion" .. name, { fg = kind_colors[name] or c.fg })
	end
	set("MayonPopup", { fg = c.brightFg, bg = c.bg })
	set("MayonPopupBorder", { fg = edge, bg = c.bg })
	set("MayonPopupTitle", { fg = c.fg, bg = c.bg })
	set("MayonFloatErrorBorder", { fg = blend(c.red, c.bg, 0.65), bg = c.bg })
	set("MayonNotificationTitle", { fg = c.brightFg, bg = c.bg })
	set("MayonNotificationBody", { fg = c.fg, bg = c.bg })
	set("MayonPanelTitle", { fg = c.muted, bg = c.bg })
	set("MayonCompletionRail", { fg = c.blue, bg = c.selection })
	for name, spec in pairs({
		HealthNormal = { fg = c.brightFg, bg = c.bg },
		MsgArea = { fg = c.fg, bg = c.bg },
		MsgSeparator = { fg = edge, bg = c.bg },
		Question = { fg = c.blue, bold = true },
		MoreMsg = { fg = c.muted },
	}) do
		set(name, spec)
	end
	return {
		SoftFloatBorder = "FloatBorder",
		WhichKeyNormal = "MayonPopup",
		WhichKeyBorder = "MayonPopupBorder",
		SnacksInputNormal = "MayonPopup",
		SnacksInputBorder = "MayonPopupBorder",
		SnacksInputTitle = "FloatTitle",
		FloatFooter = "FloatTitle",
	}
end

return M
