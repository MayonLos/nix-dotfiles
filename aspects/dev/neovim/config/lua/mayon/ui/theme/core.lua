-- Editing canvas: normal/visual/search/cursor surfaces and the single mode-mark
-- group set. Everything is palette-derived; no literal colors live here.
local M = {}

function M.apply(ctx)
	local c = ctx.palette
	local set = ctx.set
	local blend = ctx.blend
	local inactive_bg = ctx.inactive_bg
	local selection = ctx.selection
	set("Normal", { fg = c.brightFg, bg = c.bg })
	-- Empty rows inherit each window's canvas, including plugin namespaces.
	set("EndOfBuffer", { fg = c.bg, bg = "NONE" })
	set("WinBar", { fg = c.muted, bg = c.bg })
	set("WinBarNC", { fg = c.muted, bg = inactive_bg })
	set("NormalNC", { fg = c.fg, bg = inactive_bg })
	set("Visual", { fg = c.brightFg, bg = selection })
	set("VisualNOS", { fg = c.brightFg, bg = selection })
	set("Search", { fg = c.brightFg, bg = blend(c.orange, c.bg, 0.22) })
	set("IncSearch", { fg = c.deep, bg = c.orange, bold = true })
	set("CurSearch", { fg = c.deep, bg = c.orange, bold = true })
	set("LineNr", { fg = c.border, bg = c.bg })
	set("CursorLineNr", { fg = c.blue, bg = blend(c.blue, c.bg, 0.035), bold = true })
	-- A stronger wash tells the current document apart while staying in the
	-- same low-saturation blend family as Visual/Search (still a subdued tint).
	set("CursorLine", { bg = blend(c.selection, c.bg, 0.68) })
	set("Cursor", { fg = c.bg, bg = c.blue, bold = true })
	set("CursorLineSign", { bg = c.bg })
	set("SignColumn", { bg = c.bg })
	set("WinSeparator", { fg = blend(c.border, c.bg, 0.42), bg = c.bg })
	set("NonText", { fg = blend(c.muted, c.bg, 0.62) })
	set("MatchParen", { fg = c.blue, bg = "NONE", bold = true, underline = true, sp = c.blue })
	-- Nvim 0.13 standard groups: de-emphasized text and the generic diff roles
	-- used by builtin viewers.
	set("Dimmed", { fg = c.muted })
	set("Added", { fg = c.green })
	set("Changed", { fg = c.blue })
	set("Removed", { fg = c.red })
	set("TabLine", { bg = c.bg, fg = c.fg })
	set("TabLineSel", { bg = c.selection, fg = c.brightFg, bold = true })
	set("TabLineFill", { bg = c.bg, fg = c.fg })
	-- The single set of mode mark groups; the cursor adopts the same token.
	for group, token in pairs(ctx.mode_groups) do
		set(group, { fg = c[token], bg = c.selection, bold = true })
	end
	return {}
end

return M
