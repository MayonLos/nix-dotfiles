-- AI surfaces: the inline ghost-text style (Minuet links to it) and the inline
-- diff hint used by the CodeCompanion review bridge.
local M = {}

function M.apply(ctx)
	local c = ctx.palette
	local set = ctx.set
	-- AI ghost text and inline diff hints share the muted completion styling.
	set("LspInlineCompletion", { fg = c.muted, italic = true })
	set("MayonDiffHint", { fg = c.blue, bg = c.bg, bold = true })
	set("MinuetVirtualText", { link = "LspInlineCompletion" })
	return {}
end

return M
