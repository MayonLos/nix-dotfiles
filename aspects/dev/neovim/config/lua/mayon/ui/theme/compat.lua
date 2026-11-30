-- Compatibility surfaces for plugins that keep their own group names: rainbow
-- delimiters, todo-comments, Oil, Git signs, native/Mini diff, cursor and
-- tree context. Kept in one place so deleting a plugin deletes its groups here.
local M = {}

function M.apply(ctx)
	local c = ctx.palette
	local set = ctx.set
	local blend = ctx.blend
	for name, color in pairs({
		RainbowDelimiterRed = c.red,
		RainbowDelimiterYellow = c.yellow,
		RainbowDelimiterBlue = c.blue,
		RainbowDelimiterOrange = c.orange,
		RainbowDelimiterGreen = c.green,
		RainbowDelimiterViolet = c.blue,
		RainbowDelimiterCyan = c.cyan,
	}) do
		vim.api.nvim_set_hl(0, name, { fg = color })
	end

	-- TODO comments.
	for todo, color in pairs({
		FIX = c.red,
		TODO = c.blue,
		HACK = c.orange,
		WARN = c.orange,
		PERF = c.blue,
		NOTE = c.cyan,
		TEST = c.green,
	}) do
		vim.api.nvim_set_hl(0, "TodoFg" .. todo, { fg = color, bold = true })
		vim.api.nvim_set_hl(0, "TodoBg" .. todo, { fg = c.bg, bg = color, bold = true })
		vim.api.nvim_set_hl(0, "TodoSign" .. todo, { fg = color })
	end
	set("OilDir", { fg = c.blue, bold = true })
	set("OilDirIcon", { fg = c.cyan })
	set("OilDirHidden", { fg = c.muted, bold = true })
	set("OilFile", { fg = c.fg })
	set("OilFileHidden", { fg = c.muted })
	set("OilSocket", { fg = c.cyan })
	set("OilSocketHidden", { fg = c.muted })
	set("OilLink", { fg = c.cyan, underline = true })
	set("OilOrphanLink", { fg = c.red, underline = true })
	set("OilLinkHidden", { fg = c.muted, underline = true })
	set("OilOrphanLinkHidden", { fg = c.red, underline = true })
	set("OilLinkTarget", { fg = c.muted })
	set("OilOrphanLinkTarget", { fg = c.red })
	set("OilLinkTargetHidden", { fg = c.muted })
	set("OilOrphanLinkTargetHidden", { fg = c.red })
	set("OilCreate", { fg = c.green })
	set("OilDelete", { fg = c.red, strikethrough = true })
	set("OilMove", { fg = c.orange })
	set("OilCopy", { fg = c.green })
	set("OilChange", { fg = c.orange })
	set("OilRestore", { fg = c.green })
	set("OilPurge", { fg = c.red, bold = true })
	set("OilTrash", { fg = c.red })
	set("OilTrashSourcePath", { fg = c.muted, italic = true })
	set("OilHidden", { fg = c.muted })
	set("GitSignsAdd", { fg = blend(c.green, c.bg, 0.75), bg = c.bg })
	set("GitSignsChange", { fg = blend(c.blue, c.bg, 0.75), bg = c.bg })
	set("GitSignsDelete", { fg = c.red, bg = c.bg })

	-- Native CodeDiff and MiniDiff overlays share the palette.
	set("DiffAdd", { bg = blend(c.green, c.bg, 0.12), fg = c.brightFg })
	set("DiffChange", { bg = blend(c.blue, c.bg, 0.12), fg = c.brightFg })
	set("DiffText", { bg = blend(c.blue, c.bg, 0.18), fg = c.brightFg, bold = true })
	set("DiffDelete", { bg = blend(c.red, c.bg, 0.12), fg = c.brightFg })
	set("CodeDiffLineInsert", { bg = blend(c.green, c.bg, 0.12), fg = c.brightFg })
	set("CodeDiffLineDelete", { bg = blend(c.red, c.bg, 0.12), fg = c.brightFg })
	set("CodeDiffCharInsert", { bg = blend(c.green, c.bg, 0.18), fg = c.brightFg, bold = true })
	set("CodeDiffCharDelete", { bg = blend(c.red, c.bg, 0.18), fg = c.brightFg, bold = true })
	set("MiniDiffOverAdd", { link = "DiffAdd" })
	set("MiniDiffOverChange", { link = "DiffChange" })
	set("MiniDiffOverChangeBuf", { link = "DiffText" })
	set("MiniDiffOverContext", { link = "Normal" })
	set("MiniDiffOverDelete", { link = "DiffDelete" })
	set("Directory", { fg = c.blue, bold = true })
	for _, group in ipairs({ "LspReferenceText", "LspReferenceRead" }) do
		set(group, { fg = c.fg, bg = "NONE", underline = true, sp = blend(c.blue, c.bg, 0.28) })
	end
	set("LspReferenceWrite", { fg = c.fg, bg = "NONE", underline = true, sp = blend(c.blue, c.bg, 0.38) })
	set("MultiCursorCursor", { fg = c.bg, bg = c.cyan, bold = true })
	set("MultiCursorDisabledCursor", { fg = c.bg, bg = c.muted })

	-- Treesitter context header.
	set("TreesitterContext", { bg = c.bg })
	set("TreesitterContextLineNumber", { bg = c.bg, fg = c.fg })
	set("TreesitterContextSeparator", { fg = c.border, bg = c.bg })
	local links = {
		TroubleNormal = "NormalFloat",
		TroubleNormalNC = "NormalFloat",
		MultiCursorVisual = "Visual",
		MultiCursorSign = "SignColumn",
		MultiCursorMatchPreview = "Search",
		MultiCursorDisabledVisual = "Folded",
		MultiCursorDisabledSign = "SignColumn",
		SnacksIndent = "MayonIndentGuide",
		SnacksIndentScope = "MayonIndentScope",
	}
	for _, level in ipairs({ "Error", "Warn", "Info", "Debug", "Trace" }) do
		links["SnacksNotifier" .. level] = "NormalFloat"
		links["SnacksNotifierBorder" .. level] = "FloatBorder"
		local sign = vim.api.nvim_get_hl(0, { name = "DiagnosticSign" .. level, link = false })
		local severity = sign.fg or c.muted
		vim.api.nvim_set_hl(0, "SnacksNotifierTitle" .. level, { fg = c.muted, bg = c.bg })
		vim.api.nvim_set_hl(0, "SnacksNotifierIcon" .. level, { fg = severity, bg = c.bg })
	end
	return links
end

return M
