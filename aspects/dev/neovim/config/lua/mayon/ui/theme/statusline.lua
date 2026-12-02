-- Statusline, tabline, Aerial and fold surfaces. Heirline resolves these names
-- through its colors adapter; the groups stay palette-derived.
local M = {}

function M.apply(ctx)
	local c = ctx.palette
	local set = ctx.set
	local blend = ctx.blend
	local selection = ctx.selection
	set("MayonModified", { fg = c.orange, bg = c.bg, bold = true })
	set("StatusLine", { fg = c.fg, bg = c.bg })
	set("StatusLineNC", { fg = c.fg, bg = c.bg })
	set("MayonProject", { fg = c.muted, bg = c.bg })
	set("MayonPosition", { fg = c.brightFg, bg = c.bg, bold = true })
	set("MayonHeaderMuted", { fg = c.muted, bg = c.bg })
	-- The current document is the header's primary label; weight carries the
	-- hierarchy without a second accent color.
	set("MayonHeaderFile", { fg = c.brightFg, bg = c.bg, bold = true })
	set("MayonOutlineRail", { fg = c.blue, bg = selection })
	set("AerialNormal", { fg = c.fg, bg = c.bg })
	set("AerialLine", { fg = c.brightFg, bg = selection })
	set("AerialGuide", { fg = blend(c.border, c.bg, 0.24), bg = c.bg })
	set("AerialGuideLast", { link = "AerialGuide" })
	set("MayonTabAccent", { fg = c.blue, bg = c.bg })
	set("MayonTabVisible", { fg = c.fg, bg = c.bg, bold = true })
	set("MayonMuted", { fg = c.muted })
	set("MayonStatusGit", { fg = c.cyan })
	set("MayonStatusAdded", { fg = c.green })
	set("MayonStatusChanged", { fg = c.orange })
	set("MayonStatusRemoved", { fg = c.red })
	set("MayonFoldText", { fg = c.fg, bg = c.surface })
	set("MayonFoldCount", { fg = c.muted, bg = c.surface })

	return {}
end

return M
