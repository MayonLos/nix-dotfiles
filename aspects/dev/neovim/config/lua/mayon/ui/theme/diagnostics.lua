-- Diagnostics: gutter signs, undercurls, floating prose and the inline/tiny
-- inline markers. Signs keep one glyph per severity; prose stays neutral except
-- for the numbered severity prefix installed here.
local M = {}

-- Installed once as the diagnostic float prefix. The function identity is part
-- of the contract: vim.diagnostic.config must not be rewritten on every theme
-- refresh, so this must not be recreated per apply() call.
local function diagnostic_prefix(diagnostic, index)
	local severity = ({ "Error", "Warn", "Info", "Hint" })[diagnostic.severity]
	return index .. ". ", "Diagnostic" .. severity
end

function M.apply(ctx)
	local c = ctx.palette
	local set = ctx.set
	local blend = ctx.blend
	if package.loaded["vim.diagnostic"] then
		local float = vim.diagnostic.config().float
		if type(float) == "table" and float.prefix ~= diagnostic_prefix then
			vim.diagnostic.config({ float = vim.tbl_extend("force", float, { prefix = diagnostic_prefix }) })
		end
	end
	-- Diagnostics: a distinct glyph per severity (the gutter signs are the only
	-- place where all four severities must be readable at a glance).
	for severity, color in pairs({ Error = c.red, Warn = c.yellow, Info = c.cyan, Hint = c.muted }) do
		set("DiagnosticUnderline" .. severity, { sp = blend(color, c.bg, 0.52), undercurl = true })
		set("DiagnosticSign" .. severity, { fg = color, bg = c.bg })
		-- Floating prose stays neutral; the prefix carries the severity color.
		set("DiagnosticFloating" .. severity, { fg = c.brightFg, bg = c.bg })
	end
	-- Virtual text/lines (enabled on demand by the user, not this theme) mirror
	-- the undercurl tint so severity stays a quiet marker instead of a
	-- saturated sentence; the body words remain neutral in the float.
	for severity, color in pairs({ Error = c.red, Warn = c.yellow, Info = c.cyan, Hint = c.muted, Ok = c.green }) do
		set("DiagnosticVirtualText" .. severity, {
			fg = blend(color, c.bg, 0.62),
			bg = "NONE",
			italic = true,
		})
		set("DiagnosticVirtualLines" .. severity, {
			fg = blend(color, c.bg, 0.62),
			bg = "NONE",
		})
	end
	set("DiagnosticError", { fg = c.red })
	set("DiagnosticWarn", { fg = c.yellow })
	set("DiagnosticInfo", { fg = c.cyan })
	set("DiagnosticHint", { fg = c.muted })
	set("DiagnosticOk", { fg = c.green })
	local diagnostic_inline = blend(c.yellow, c.bg, 0.62)
	set("MayonDiagnosticInline", { fg = diagnostic_inline, bg = "NONE", italic = true })
	-- tiny-inline-diagnostic: one restrained italic body color across all
	-- severity permutations (signs and undercurls carry the real severity).
	set("TinyInlineDiagnosticVirtualTextBg", { bg = "NONE" })
	for _, name in ipairs({ "Error", "Warn", "Info", "Hint" }) do
		for _, suffix in ipairs({ "", "CursorLine", "NoBg" }) do
			set("TinyInlineDiagnosticVirtualText" .. name .. suffix, {
				fg = diagnostic_inline,
				bg = "NONE",
				italic = true,
			})
			set("TinyInlineInvDiagnosticVirtualText" .. name .. suffix, {
				fg = diagnostic_inline,
				bg = "NONE",
				italic = true,
			})
		end
		for _, secondary in ipairs({ "Error", "Warn", "Info", "Hint" }) do
			set("TinyInlineDiagnosticVirtualText" .. name .. "Mix" .. secondary, {
				fg = diagnostic_inline,
				bg = "NONE",
				italic = true,
			})
		end
	end
	for _, suffix in ipairs({ "", "CursorLine", "NoBg" }) do
		set("TinyInlineDiagnosticVirtualTextArrow" .. suffix, { fg = diagnostic_inline, bg = "NONE", italic = true })
	end
	return {}
end

return M
